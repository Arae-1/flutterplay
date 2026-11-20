// SPDX-License-Identifier: GPL-3.0-or-later
// The calculation is in the Rust crate araeplay_group_crypto (rust/crates/araeplay-group-crypto).
#include "group/cpace.h"

#include <sodium.h>

namespace Araeplay::Cpace
{
void wipe(QByteArray &data)
{
    if (!data.isEmpty()) {
        sodium_memzero(data.data(), static_cast<size_t>(data.size()));
    }
}
} // namespace Araeplay::Cpace
