// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The class that holds the configuration file of the visualiser. It is not part of the Rust bridge (see visualiserfile.h).

#include <KSharedConfig>

#include <QString>

namespace Flutterplay
{
class VisualiserFile
{
public:
    explicit VisualiserFile(KSharedConfig::Ptr config);

    bool readBool(const QString &key, bool fallback) const;
    int readInt(const QString &key, int fallback) const;
    double readDouble(const QString &key, double fallback) const;
    QString readText(const QString &key, const QString &fallback) const;
    void writeBool(const QString &key, bool value) const;
    void writeInt(const QString &key, int value) const;
    void writeDouble(const QString &key, double value) const;
    void writeText(const QString &key, const QString &value) const;
    void sync() const;

private:
    KSharedConfig::Ptr m_config;
};
} // namespace Flutterplay
