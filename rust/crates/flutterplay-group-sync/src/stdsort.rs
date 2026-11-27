// SPDX-License-Identifier: GPL-3.0-or-later
//! The algorithm of `std::sort` of libstdc++ (GCC 16, `bits/stl_algo.h` and `bits/stl_heap.h`).
//!
//! `std::sort` is not stable. The order of elements with equal keys depends on the algorithm.
//! The clock sync picks the samples with the lowest delay.
//! So the order of samples with equal delays changes the estimate.
//! The port keeps the same order as the C++ code.
//! The test `matches_the_sort_of_libstdcxx` compares the result with the golden file of the C++ program.

/// Elements that are equal under `less` can end in another order than in the input, as in `std::sort`.
pub(crate) fn sort_by<T: Copy>(values: &mut [T], mut less: impl FnMut(&T, &T) -> bool) {
    let count = values.len();
    if count == 0 {
        return;
    }
    introsort_loop(values, 0, count, floor_log2(count) * 2, &mut less);
    final_insertion_sort(values, &mut less);
}

const THRESHOLD: usize = 16;

fn floor_log2(value: usize) -> usize {
    (usize::BITS - 1 - value.leading_zeros()) as usize
}

fn introsort_loop<T: Copy>(
    values: &mut [T],
    first: usize,
    mut last: usize,
    mut depth_limit: usize,
    less: &mut impl FnMut(&T, &T) -> bool,
) {
    while last - first > THRESHOLD {
        if depth_limit == 0 {
            // `partial_sort(first, last, last)`: the heap select has nothing to do, so a heap sort remains.
            heap_sort(&mut values[first..last], less);
            return;
        }
        depth_limit -= 1;
        let cut = unguarded_partition_pivot(values, first, last, less);
        introsort_loop(values, cut, last, depth_limit, less);
        last = cut;
    }
}

fn unguarded_partition_pivot<T: Copy>(
    values: &mut [T],
    first: usize,
    last: usize,
    less: &mut impl FnMut(&T, &T) -> bool,
) -> usize {
    let mid = first + (last - first) / 2;
    let second = first + 1;
    move_median_to_first(values, first, second, mid, last - 1, less);
    unguarded_partition(values, second, last, first, less)
}

fn move_median_to_first<T: Copy>(
    values: &mut [T],
    result: usize,
    a: usize,
    b: usize,
    c: usize,
    less: &mut impl FnMut(&T, &T) -> bool,
) {
    if less(&values[a], &values[b]) {
        if less(&values[b], &values[c]) {
            values.swap(result, b);
        } else if less(&values[a], &values[c]) {
            values.swap(result, c);
        } else {
            values.swap(result, a);
        }
    } else if less(&values[a], &values[c]) {
        values.swap(result, a);
    } else if less(&values[b], &values[c]) {
        values.swap(result, c);
    } else {
        values.swap(result, b);
    }
}

fn unguarded_partition<T: Copy>(
    values: &mut [T],
    mut first: usize,
    mut last: usize,
    pivot: usize,
    less: &mut impl FnMut(&T, &T) -> bool,
) -> usize {
    loop {
        while less(&values[first], &values[pivot]) {
            first += 1;
        }
        last -= 1;
        while less(&values[pivot], &values[last]) {
            last -= 1;
        }
        if first >= last {
            return first;
        }
        values.swap(first, last);
        first += 1;
    }
}

fn final_insertion_sort<T: Copy>(values: &mut [T], less: &mut impl FnMut(&T, &T) -> bool) {
    let count = values.len();
    if count > THRESHOLD {
        insertion_sort(values, 0, THRESHOLD, less);
        for index in THRESHOLD..count {
            unguarded_linear_insert(values, index, less);
        }
    } else {
        insertion_sort(values, 0, count, less);
    }
}

fn insertion_sort<T: Copy>(
    values: &mut [T],
    first: usize,
    last: usize,
    less: &mut impl FnMut(&T, &T) -> bool,
) {
    if first == last {
        return;
    }
    for index in first + 1..last {
        if less(&values[index], &values[first]) {
            let value = values[index];
            values.copy_within(first..index, first + 1);
            values[first] = value;
        } else {
            unguarded_linear_insert(values, index, less);
        }
    }
}

fn unguarded_linear_insert<T: Copy>(
    values: &mut [T],
    mut last: usize,
    less: &mut impl FnMut(&T, &T) -> bool,
) {
    let value = values[last];
    // The `last > 0` test cannot change the result for an order that is valid. It only stops a read before the start.
    while last > 0 && less(&value, &values[last - 1]) {
        values[last] = values[last - 1];
        last -= 1;
    }
    values[last] = value;
}

/// `make_heap` and `sort_heap` of the range.
fn heap_sort<T: Copy>(values: &mut [T], less: &mut impl FnMut(&T, &T) -> bool) {
    make_heap(values, less);
    let mut end = values.len();
    while end > 1 {
        end -= 1;
        // `pop_heap(first, end, end)`: the top goes to `end`, the old value of `end` is sifted in.
        let value = values[end];
        values[end] = values[0];
        adjust_heap(&mut values[..end], 0, value, less);
    }
}

fn make_heap<T: Copy>(values: &mut [T], less: &mut impl FnMut(&T, &T) -> bool) {
    let len = values.len();
    if len < 2 {
        return;
    }
    let mut parent = (len - 2) / 2;
    loop {
        let value = values[parent];
        adjust_heap(values, parent, value, less);
        if parent == 0 {
            return;
        }
        parent -= 1;
    }
}

fn adjust_heap<T: Copy>(
    heap: &mut [T],
    hole_index: usize,
    value: T,
    less: &mut impl FnMut(&T, &T) -> bool,
) {
    let len = heap.len();
    let top_index = hole_index;
    let mut hole = hole_index;
    let mut second_child = hole_index;
    while second_child < len.saturating_sub(1) / 2 {
        second_child = 2 * (second_child + 1);
        if less(&heap[second_child], &heap[second_child - 1]) {
            second_child -= 1;
        }
        heap[hole] = heap[second_child];
        hole = second_child;
    }
    if len.is_multiple_of(2) && second_child == (len - 2) / 2 {
        second_child = 2 * (second_child + 1);
        heap[hole] = heap[second_child - 1];
        hole = second_child - 1;
    }
    push_heap(heap, hole, top_index, value, less);
}

fn push_heap<T: Copy>(
    heap: &mut [T],
    mut hole: usize,
    top_index: usize,
    value: T,
    less: &mut impl FnMut(&T, &T) -> bool,
) {
    while hole > top_index {
        let parent = (hole - 1) / 2;
        if !less(&heap[parent], &value) {
            break;
        }
        heap[hole] = heap[parent];
        hole = parent;
    }
    heap[hole] = value;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The golden lines of the C++ program: "sort N KEYS... = ORDER...".
    #[test]
    fn matches_the_sort_of_libstdcxx() {
        let mut checked = 0;
        for line in include_str!("../golden/golden.txt").lines() {
            let Some(rest) = line.strip_prefix("sort ") else {
                continue;
            };
            let (head, order) = rest.split_once(" = ").expect("a line with =");
            let mut numbers = head.split(' ');
            let count: usize = numbers.next().unwrap().parse().unwrap();
            let keys: Vec<i64> = numbers.map(|n| n.parse().unwrap()).collect();
            assert_eq!(keys.len(), count);
            let expected: Vec<usize> = order.split(' ').map(|n| n.parse().unwrap()).collect();
            let mut indices: Vec<usize> = (0..count).collect();
            sort_by(&mut indices, |a, b| keys[*a] < keys[*b]);
            assert_eq!(indices, expected, "keys {keys:?}");
            checked += 1;
        }
        assert_eq!(checked, 600 + 16);
    }

    #[test]
    fn sorts_the_keys() {
        let mut values: Vec<i64> = (0..100).map(|n| (n * 37) % 23).collect();
        let mut expected = values.clone();
        expected.sort();
        sort_by(&mut values, |a, b| a < b);
        assert_eq!(values, expected);
    }
}
