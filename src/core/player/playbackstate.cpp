// SPDX-License-Identifier: GPL-3.0-or-later
#include "core/player/playbackstate.h"

#include <mpv/client.h>

namespace Araeplay
{
unsigned long mpvClientApiVersion()
{
    return mpv_client_api_version();
}
} // namespace Araeplay
