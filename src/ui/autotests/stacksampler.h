// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// A sampling profiler for the benchmark tst_uistart. A helper thread sends a signal to the main thread at a fixed rate. The signal
// handler stores the addresses of the stack. The sampler writes them as lines "module+offset" to a file, and the script
// "stacksampler-report.py" (in the same directory) turns the file into a table of the functions.
// The sampler is off unless the benchmark gets the file name in the variable FLUTTERPLAY_BENCH_PROFILE.

#include <QByteArray>

#include <atomic>
#include <csignal>
#include <cstdio>
#include <thread>

#include <dlfcn.h>
#include <execinfo.h>
#include <pthread.h>
#include <unistd.h>

namespace Flutterplay
{
class StackSampler
{
public:
    static constexpr int kDepth = 48;
    static constexpr int kCapacity = 200000;

    explicit StackSampler(const QByteArray &fileName)
        : m_fileName(fileName)
    {
    }

    ~StackSampler()
    {
        stop();
    }

    void start(int intervalUs)
    {
        if (m_fileName.isEmpty() || m_thread.joinable()) {
            return;
        }
        s_samples = new Sample[kCapacity];
        s_count = 0;
        void *warm[2];
        backtrace(warm, 2); // The first call loads the unwinder. It must not happen in the signal handler.
        struct sigaction action {};
        action.sa_handler = &StackSampler::handle;
        action.sa_flags = SA_RESTART;
        sigemptyset(&action.sa_mask);
        sigaction(SIGPROF, &action, nullptr);
        const pthread_t target = pthread_self();
        m_running = true;
        m_thread = std::thread([this, target, intervalUs]() {
            while (m_running) {
                usleep(intervalUs);
                if (m_enabled) {
                    pthread_kill(target, SIGPROF);
                }
            }
        });
    }

    /// Samples are taken only while the sampler is enabled.
    void setEnabled(bool enabled)
    {
        m_enabled = enabled;
    }

    void stop()
    {
        if (!m_thread.joinable()) {
            return;
        }
        m_running = false;
        m_thread.join();
        std::FILE *file = std::fopen(m_fileName.constData(), "w");
        for (int i = 0; file && i < s_count; ++i) {
            for (int frame = 0; frame < s_samples[i].depth; ++frame) {
                Dl_info info;
                if (dladdr(s_samples[i].frames[frame], &info) && info.dli_fname) {
                    const auto offset = static_cast<const char *>(s_samples[i].frames[frame]) - static_cast<const char *>(info.dli_fbase);
                    std::fprintf(file, "%s+0x%lx\n", info.dli_fname, static_cast<unsigned long>(offset));
                } else {
                    std::fprintf(file, "?+0x0\n");
                }
            }
            std::fprintf(file, "--\n");
        }
        if (file) {
            std::fclose(file);
        }
        delete[] s_samples;
        s_samples = nullptr;
    }

private:
    struct Sample {
        void *frames[kDepth];
        int depth;
    };

    static void handle(int)
    {
        const int index = s_count;
        if (index < kCapacity) {
            s_samples[index].depth = backtrace(s_samples[index].frames, kDepth);
            s_count = index + 1;
        }
    }

    inline static Sample *s_samples = nullptr;
    inline static volatile std::sig_atomic_t s_count = 0;

    QByteArray m_fileName;
    std::thread m_thread;
    std::atomic<bool> m_running{false};
    std::atomic<bool> m_enabled{false};
};
} // namespace Flutterplay
