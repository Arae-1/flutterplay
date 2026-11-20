// SPDX-License-Identifier: GPL-3.0-or-later
// Reference numbers of the sync logic of the C++ code (src/group), for the Rust crate araeplay_group_sync.
//
// The generator compiles the C++ sources clocksync.cpp, delaymodel.cpp, and driftcontroller.cpp by path. It needs only the
// Qt headers (no Qt library) and a C++ standard library of GCC 16 (the random distributions differ between versions).
// The file golden.txt was made with GCC 16.2.1 and Qt 6.11.2 from the sources of the commit 7a8f352.
//
// Build and run, from the root of the repository:
//   g++ -std=c++20 -O1 -DQT_NO_VERSION_TAGGING -I src -I /usr/include/qt6 -I /usr/include/qt6/QtCore -fPIC \
//       rust/crates/araeplay-group-sync/golden/gen_golden.cpp src/group/clocksync.cpp src/group/delaymodel.cpp \
//       src/group/driftcontroller.cpp -o /tmp/gen_golden
//   /tmp/gen_golden > rust/crates/araeplay-group-sync/golden/golden.txt
//
// Lines of the file (a double is written as its 16 hex digits, the bits):
//   mt SEED OUT1 OUT2 OUT3 OUT10000          std::mt19937_64
//   real SEED V1..V8                         std::uniform_real_distribution<double>(-20, 20)
//   normal SEED V1..V8                       std::normal_distribution<double>(0, 20) (two values per polar step)
//   int SEED LO HI V1..V8                    std::uniform_int_distribution<qint64>(LO, HI)
//   delay DELAY JITTER SEED A1..A40          DelayModel, the send times are i * 100 ms
//   sort N KEYS... = PERM...                 std::sort of N pointers by key. PERM is the order of the original indices.
//   sim OFFSET NORMAL MEAN95.. (see below)   the simulation of tst_clocksync: burst mean, p95, max, window mean, p95, max
//   trace SEED STEP OFFSET BEST SETTLED      ClockSyncEstimator after each sample of a scripted run
#include "group/clocksync.h"
#include "group/delaymodel.h"
#include "group/driftcontroller.h"

#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <random>
#include <vector>

using namespace Araeplay;

namespace
{
constexpr qint64 ms = 1'000'000;

std::string hex(double value)
{
    std::uint64_t bits;
    std::memcpy(&bits, &value, sizeof bits);
    char text[17];
    std::snprintf(text, sizeof text, "%016llx", static_cast<unsigned long long>(bits));
    return text;
}

struct ErrorStats {
    double meanMs = 0;
    double p95Ms = 0;
    double maxMs = 0;
};

// The same function as simulateLink of tst_clocksync.cpp.
void simulateLink(qint64 trueOffset, bool normalJitter, int seeds, ErrorStats &afterBurst, ErrorStats &afterWindow)
{
    std::vector<double> burstErrors;
    std::vector<double> windowErrors;
    for (int seed = 0; seed < seeds; ++seed) {
        std::mt19937_64 random(seed);
        std::uniform_real_distribution<double> uniform(-20, 20);
        std::normal_distribution<double> normal(0, 20);
        const auto delay = [&]() {
            const double jitter = normalJitter ? std::clamp(normal(random), -40.0, 40.0) : uniform(random);
            return qint64((80 + jitter) * ms);
        };
        std::vector<ClockSample> samples;
        for (int i = 0; i < 16 + 30; ++i) {
            ClockSample sample;
            sample.t1 = 1'000 * ms + (i < 16 ? i * 50 * ms : 750 * ms + (i - 15) * 2'000 * ms);
            sample.t2 = sample.t1 + delay() + trueOffset;
            sample.t3 = sample.t2;
            sample.t4 = sample.t3 - trueOffset + delay();
            samples.push_back(sample);
        }
        std::sort(samples.begin(), samples.end(), [](const auto &a, const auto &b) { return a.t4 < b.t4; });
        ClockSyncEstimator estimator;
        for (size_t i = 0; i < samples.size(); ++i) {
            estimator.addSample(samples[i]);
            if (i == 15) {
                burstErrors.push_back(std::abs(double(estimator.offsetNs() - trueOffset)) / ms);
            }
        }
        windowErrors.push_back(std::abs(double(estimator.offsetNs() - trueOffset)) / ms);
    }
    const auto stats = [](std::vector<double> &errors) {
        std::sort(errors.begin(), errors.end());
        double sum = 0;
        for (double error : errors) {
            sum += error;
        }
        return ErrorStats{sum / double(errors.size()), errors[errors.size() * 95 / 100], errors.back()};
    };
    afterBurst = stats(burstErrors);
    afterWindow = stats(windowErrors);
}

struct Lcg {
    std::uint64_t state;
    std::uint64_t next()
    {
        state = state * 6364136223846793005ULL + 1442695040888963407ULL;
        return state >> 33;
    }
};
} // namespace

int main()
{
    for (std::uint64_t seed : {0ULL, 1ULL, 2ULL, 3ULL, 7ULL, 42ULL, 43ULL, 5489ULL}) {
        std::mt19937_64 random(seed);
        const std::uint64_t first = random();
        const std::uint64_t second = random();
        const std::uint64_t third = random();
        for (int i = 3; i < 9999; ++i) {
            random();
        }
        std::printf("mt %llu %llu %llu %llu %llu\n", (unsigned long long)seed, (unsigned long long)first, (unsigned long long)second,
                    (unsigned long long)third, (unsigned long long)random());
    }
    for (int seed = 0; seed < 3; ++seed) {
        std::mt19937_64 random(seed);
        std::uniform_real_distribution<double> uniform(-20, 20);
        std::printf("real %d", seed);
        for (int i = 0; i < 8; ++i) {
            std::printf(" %s", hex(uniform(random)).c_str());
        }
        std::printf("\n");
        std::mt19937_64 random2(seed);
        std::normal_distribution<double> normal(0, 20);
        std::printf("normal %d", seed);
        for (int i = 0; i < 8; ++i) {
            std::printf(" %s", hex(normal(random2)).c_str());
        }
        std::printf("\n");
    }
    const qint64 ranges[][2] = {{0, 5 * ms}, {0, 50 * ms}, {0, 30 * ms}, {0, 1}, {0, 0}, {-3, 1'000'000'007}};
    for (const auto &range : ranges) {
        std::mt19937_64 random(11);
        std::uniform_int_distribution<qint64> distribution(range[0], range[1]);
        std::printf("int 11 %lld %lld", (long long)range[0], (long long)range[1]);
        for (int i = 0; i < 8; ++i) {
            std::printf(" %lld", (long long)distribution(random));
        }
        std::printf("\n");
    }
    const DelayModel::Config delayConfigs[] = {{20 * ms, 0, 1}, {20 * ms, 5 * ms, 7}, {0, 50 * ms, 3}, {10 * ms, 10 * ms, 42},
                                               {10 * ms, 10 * ms, 43}, {15 * ms, 5 * ms, 1}, {15 * ms, 5 * ms, 2},
                                               {15 * ms, 5 * ms, 3}, {15 * ms, 5 * ms, 4}, {5 * ms, 1 * ms, 1},
                                               {5 * ms, 1 * ms, 2}, {1 * ms, 30 * ms, 5}};
    for (const auto &config : delayConfigs) {
        DelayModel model(config);
        std::printf("delay %lld %lld %llu", (long long)config.delayNs, (long long)config.jitterNs, (unsigned long long)config.seed);
        for (int i = 0; i < 40; ++i) {
            std::printf(" %lld", (long long)model.arrivalTimeNs(qint64(i) * 100 * ms));
        }
        std::printf("\n");
    }
    // The order of equal keys after std::sort. Sizes from 1 to 40, with many ties, and sorted or reversed runs.
    Lcg lcg{12345};
    for (int round = 0; round < 600; ++round) {
        const int n = 1 + int(lcg.next() % 40);
        const int range = 1 + int(lcg.next() % (round % 3 == 0 ? 2 : (round % 3 == 1 ? 5 : 40)));
        std::vector<qint64> keys(n);
        for (auto &key : keys) {
            key = qint64(lcg.next() % range);
        }
        if (round % 7 == 0) {
            std::sort(keys.begin(), keys.end());
        } else if (round % 11 == 0) {
            std::sort(keys.begin(), keys.end(), std::greater<>());
        }
        std::vector<const qint64 *> pointers;
        for (const auto &key : keys) {
            pointers.push_back(&key);
        }
        std::sort(pointers.begin(), pointers.end(), [](const auto *a, const auto *b) { return *a < *b; });
        std::printf("sort %d", n);
        for (qint64 key : keys) {
            std::printf(" %lld", (long long)key);
        }
        std::printf(" =");
        for (const auto *pointer : pointers) {
            std::printf(" %d", int(pointer - keys.data()));
        }
        std::printf("\n");
    }
    // Inputs that make the introsort use the heap sort (the depth limit): the sizes up to 32 are those of the sample window.
    for (int n = 17; n <= 32; ++n) {
        std::vector<qint64> keys(n);
        for (int i = 0; i < n; ++i) {
            // The "organ pipe" and "median of three killer" shapes.
            keys[i] = i < n / 2 ? 2 * i : 2 * (n - i) - 1;
        }
        std::vector<const qint64 *> pointers;
        for (const auto &key : keys) {
            pointers.push_back(&key);
        }
        std::sort(pointers.begin(), pointers.end(), [](const auto *a, const auto *b) { return *a < *b; });
        std::printf("sort %d", n);
        for (qint64 key : keys) {
            std::printf(" %lld", (long long)key);
        }
        std::printf(" =");
        for (const auto *pointer : pointers) {
            std::printf(" %d", int(pointer - keys.data()));
        }
        std::printf("\n");
    }
    for (int row = 0; row < 4; ++row) {
        const qint64 trueOffset = row % 2 == 0 ? 0 : 5'000 * ms;
        const bool normalJitter = row >= 2;
        ErrorStats burst;
        ErrorStats window;
        simulateLink(trueOffset, normalJitter, 500, burst, window);
        std::printf("sim %lld %d %s %s %s %s %s %s\n", (long long)trueOffset, int(normalJitter), hex(burst.meanMs).c_str(),
                    hex(burst.p95Ms).c_str(), hex(burst.maxMs).c_str(), hex(window.meanMs).c_str(), hex(window.p95Ms).c_str(),
                    hex(window.maxMs).c_str());
    }
    // A scripted run with jumps, noise, and bad samples. The Rust test makes the same samples with the same generator.
    for (std::uint64_t seed : {1ULL, 2ULL, 3ULL}) {
        Lcg random{seed};
        ClockSyncEstimator estimator;
        qint64 offset = 250 * ms;
        qint64 t1 = 1'000 * ms;
        for (int step = 0; step < 300; ++step) {
            if (random.next() % 40 == 0) {
                offset += qint64(random.next() % 60) * ms - 30 * ms;
            }
            const qint64 toHost = qint64(3 + random.next() % (step % 50 == 0 ? 60 : 8)) * ms;
            const qint64 toMember = qint64(3 + random.next() % (step % 37 == 0 ? 60 : 8)) * ms;
            const qint64 hold = qint64(random.next() % 3) * ms;
            ClockSample sample;
            sample.t1 = t1;
            sample.t2 = t1 + toHost + offset;
            sample.t3 = sample.t2 + hold;
            sample.t4 = sample.t3 - offset + toMember;
            t1 += 50 * ms;
            estimator.addSample(sample);
            std::printf("trace %llu %d %lld %lld %d %d\n", (unsigned long long)seed, step, (long long)estimator.offsetNs(),
                        (long long)estimator.bestDelayNs(), int(estimator.isSettled()), int(estimator.hasEstimate()));
        }
    }
    return 0;
}
