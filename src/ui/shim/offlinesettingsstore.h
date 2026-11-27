// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// The stored offline settings, as the Rust object Offline sees them. The object reads the values once at the start and writes them
// after its own commands (the core sends the new values in Update::OfflineSettings). The class is an interface: the application
// gives an implementation that stores the values in the settings of the application (src/ui/glue/offlinesettingsstore.h).
//
// The three values cross the boundary as plain values, as the settings file holds them: the folder (empty means the default
// folder), the quality key (for example "original" or "mp3@192"), and the flag of the first choice.

#include <QString>

namespace Flutterplay::Shim
{
class OfflineSettingsStore
{
public:
    virtual ~OfflineSettingsStore() = default;
    OfflineSettingsStore() = default;
    OfflineSettingsStore(const OfflineSettingsStore &) = delete;
    OfflineSettingsStore &operator=(const OfflineSettingsStore &) = delete;

    virtual QString storageDirectory() const = 0;
    virtual QString qualityKey() const = 0;
    virtual bool storageChosen() const = 0;
    /// Store the values. The store cleans them: it keeps no folder that is not absolute and no quality that is not allowed.
    virtual void store(const QString &storageDirectory, const QString &qualityKey, bool storageChosen) = 0;
};

// The calls of the Rust bridge. cxx cannot call a virtual member of an opaque type, so these functions do it.
inline QString storedOfflineDirectory(const OfflineSettingsStore &store)
{
    return store.storageDirectory();
}

inline QString storedOfflineQuality(const OfflineSettingsStore &store)
{
    return store.qualityKey();
}

inline bool storedOfflineChosen(const OfflineSettingsStore &store)
{
    return store.storageChosen();
}

inline void storeOfflineValues(OfflineSettingsStore &store, const QString &storageDirectory, const QString &qualityKey, bool storageChosen)
{
    store.store(storageDirectory, qualityKey, storageChosen);
}
} // namespace Flutterplay::Shim
