// SPDX-License-Identifier: GPL-3.0-or-later
//! Rolling waveform history for the visualiser. The file matches `waveformhistory.*` of the C++ code.

use std::collections::VecDeque;

/// One waveform column. It holds the smallest and the largest sample of a block.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct WaveformColumn {
    pub minimum: f32,
    pub maximum: f32,
}

/// Fixed-length history of waveform columns ordered from oldest to newest.
#[derive(Debug, Clone, PartialEq)]
pub struct WaveformHistory {
    columns: VecDeque<WaveformColumn>,
}

impl Default for WaveformHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl WaveformHistory {
    /// Number of columns retained in the history.
    pub const COLUMNS: usize = 64;

    /// Create a silent history containing [`Self::COLUMNS`] zero columns.
    pub fn new() -> Self {
        Self {
            columns: VecDeque::from(vec![WaveformColumn::default(); Self::COLUMNS]),
        }
    }

    /// Push the minimum and maximum sample values of one audio block.
    ///
    /// Clamp values to `[-1.0, 1.0]` and treat `NaN` as `0.0`.
    pub fn push(&mut self, minimum: f32, maximum: f32) {
        let min_val = if minimum.is_nan() {
            0.0
        } else {
            minimum.clamp(-1.0, 1.0)
        };
        let max_val = if maximum.is_nan() {
            0.0
        } else {
            maximum.clamp(-1.0, 1.0)
        };
        self.columns.pop_front();
        self.columns.push_back(WaveformColumn {
            minimum: min_val.min(max_val),
            maximum: min_val.max(max_val),
        });
    }

    /// Push one block of silence.
    pub fn push_silence(&mut self) {
        self.push(0.0, 0.0);
    }

    /// Reset all columns to silence.
    pub fn reset(&mut self) {
        for column in &mut self.columns {
            *column = WaveformColumn::default();
        }
    }

    /// Return all columns ordered from oldest to newest.
    pub fn columns(&self) -> Vec<WaveformColumn> {
        self.columns.iter().copied().collect()
    }

    /// Return `true` when all columns are silent.
    pub fn is_silent(&self) -> bool {
        self.columns
            .iter()
            .all(|column| *column == WaveformColumn::default())
    }
}
