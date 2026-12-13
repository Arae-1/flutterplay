#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Installs the AppImage for the current user.
# Use the --system option to install the AppImage for all users.
# The script installs the payload file under a stable name.
# The script installs a desktop file, an icon file, and a metainfo file.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$SCRIPT_DIR/../.." && pwd)"

print_usage() {
    cat <<'EOF'
Usage: packaging/appimage/install.sh [--user | --system] [--uninstall] [-h | --help] [path-to-AppImage]

Options:
  --user       Install for the current user. This mode is the default.
  --system     Install for all users. The script uses sudo.
  --uninstall  Remove the installed files.
  -h, --help   Show this help text.

Argument:
  path-to-AppImage
      AppImage file to install. The script uses the newest
      dist/flutterplay-*-x86_64.AppImage file if you omit the path.
EOF
}

die() {
    printf 'Error: %s\n' "$*" >&2
    exit 1
}

warn() {
    printf 'Warning: %s\n' "$*" >&2
}

usage_error() {
    printf 'Error: %s\n' "$*" >&2
    print_usage >&2
    exit 2
}

# Parse the command line.
MODE="user"
USER_SEEN=0
SYSTEM_SEEN=0
UNINSTALL=0
END_OF_OPTIONS=0
SOURCE=""
SOURCE_GIVEN=0

while [ "$#" -gt 0 ]; do
    if [ "$END_OF_OPTIONS" -eq 1 ]; then
        if [ "$SOURCE_GIVEN" -eq 1 ]; then
            usage_error "Give at most one AppImage path."
        fi
        SOURCE="$1"
        SOURCE_GIVEN=1
        shift
        continue
    fi
    case "$1" in
        -h|--help)
            print_usage
            exit 0
            ;;
        --user)
            USER_SEEN=1
            ;;
        --system)
            SYSTEM_SEEN=1
            ;;
        --uninstall)
            UNINSTALL=1
            ;;
        --)
            END_OF_OPTIONS=1
            ;;
        -*)
            usage_error "Unknown option: $1"
            ;;
        *)
            if [ "$SOURCE_GIVEN" -eq 1 ]; then
                usage_error "Give at most one AppImage path."
            fi
            SOURCE="$1"
            SOURCE_GIVEN=1
            ;;
    esac
    shift
done

if [ "$USER_SEEN" -eq 1 ] && [ "$SYSTEM_SEEN" -eq 1 ]; then
    usage_error "Give --user or --system. Do not give both options."
fi
if [ "$SYSTEM_SEEN" -eq 1 ]; then
    MODE="system"
fi

# Resolve the destination paths for the mode.
if [ "$MODE" = "system" ]; then
    PAYLOAD="/opt/flutterplay/flutterplay.AppImage"
    DESKTOP_DEST="/usr/local/share/applications/local.arae.flutterplay.desktop"
    ICON_DEST="/usr/local/share/icons/hicolor/scalable/apps/local.arae.flutterplay.svg"
    METAINFO_DEST="/usr/local/share/metainfo/local.arae.flutterplay.metainfo.xml"
    SYMLINK_PATH="/usr/local/bin/flutterplay"
    APPLICATIONS_DIR="/usr/local/share/applications"
    HICOLOR_DIR="/usr/local/share/icons/hicolor"
else
    DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
    BIN_HOME="${XDG_BIN_HOME:-$HOME/.local/bin}"
    case "$DATA_HOME" in
        /*) ;;
        *) DATA_HOME="$PWD/$DATA_HOME" ;;
    esac
    case "$BIN_HOME" in
        /*) ;;
        *) BIN_HOME="$PWD/$BIN_HOME" ;;
    esac
    PAYLOAD="$DATA_HOME/appimages/flutterplay.AppImage"
    DESKTOP_DEST="$DATA_HOME/applications/local.arae.flutterplay.desktop"
    ICON_DEST="$DATA_HOME/icons/hicolor/scalable/apps/local.arae.flutterplay.svg"
    METAINFO_DEST="$DATA_HOME/metainfo/local.arae.flutterplay.metainfo.xml"
    SYMLINK_PATH="$BIN_HOME/flutterplay"
    APPLICATIONS_DIR="$DATA_HOME/applications"
    HICOLOR_DIR="$DATA_HOME/icons/hicolor"
fi

# Use sudo only for file operations in system mode.
SUDO_CMD=()
if [ "$MODE" = "system" ] && [ "$EUID" -ne 0 ]; then
    SUDO_CMD=(sudo)
fi

check_destination_paths() {
    local dest_path
    local dest_paths=("$PAYLOAD" "$DESKTOP_DEST" "$ICON_DEST" "$METAINFO_DEST" "$SYMLINK_PATH")
    for dest_path in "${dest_paths[@]}"; do
        case "$dest_path" in
            *" "*|*'"'*)
                die "Destination path contains a space or a double quote: $dest_path"
                ;;
        esac
    done
}

check_sudo_available() {
    if [ "$MODE" = "system" ] && [ "$EUID" -ne 0 ]; then
        if ! command -v sudo >/dev/null 2>&1; then
            die "System mode needs sudo. Sudo is not installed."
        fi
    fi
}

refresh_caches() {
    if command -v update-desktop-database >/dev/null 2>&1; then
        if [ -d "$APPLICATIONS_DIR" ]; then
            if ! "${SUDO_CMD[@]}" update-desktop-database "$APPLICATIONS_DIR" >/dev/null 2>&1; then
                warn "update-desktop-database failed for $APPLICATIONS_DIR"
            fi
        fi
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1; then
        if [ -d "$HICOLOR_DIR" ]; then
            # The -t option ignores a missing index.theme file.
            # The -f option overwrites an existing cache file.
            if ! "${SUDO_CMD[@]}" gtk-update-icon-cache -q -f -t "$HICOLOR_DIR" >/dev/null 2>&1; then
                warn "gtk-update-icon-cache failed for $HICOLOR_DIR"
            fi
        fi
    fi
}

print_summary() {
    printf 'Mode: %s\n' "$MODE"
    if [ "$UNINSTALL" -eq 0 ]; then
        printf 'Source: %s\n' "$SOURCE"
    fi
    printf 'Payload: %s\n' "$PAYLOAD"
    printf 'Desktop file: %s\n' "$DESKTOP_DEST"
    printf 'Icon file: %s\n' "$ICON_DEST"
    printf 'Metainfo file: %s\n' "$METAINFO_DEST"
    printf 'Symlink: %s\n' "$SYMLINK_PATH"
}

# Remove the installed files. The script does not remove settings files.
if [ "$UNINSTALL" -eq 1 ]; then
    check_destination_paths
    check_sudo_available

    remove_file() {
        local file_path="$1"
        if ! "${SUDO_CMD[@]}" rm -f -- "$file_path"; then
            warn "Cannot remove $file_path"
        fi
    }

    remove_file "$PAYLOAD"
    remove_file "$DESKTOP_DEST"
    remove_file "$ICON_DEST"
    remove_file "$METAINFO_DEST"

    if [ -L "$SYMLINK_PATH" ]; then
        symlink_target="$(readlink -- "$SYMLINK_PATH")"
        if [ "$symlink_target" = "$PAYLOAD" ]; then
            remove_file "$SYMLINK_PATH"
        else
            warn "Symlink $SYMLINK_PATH points to $symlink_target. The script leaves the symlink unchanged."
        fi
    elif [ -e "$SYMLINK_PATH" ]; then
        warn "$SYMLINK_PATH is not a symlink. The script leaves the file unchanged."
    fi

    refresh_caches
    print_summary
    exit 0
fi

# Select the newest AppImage file if the user gave no path.
if [ "$SOURCE_GIVEN" -eq 0 ]; then
    SEARCH_GLOB="$REPO/dist/flutterplay-*-x86_64.AppImage"
    shopt -s nullglob
    CANDIDATES=("$REPO"/dist/flutterplay-*-x86_64.AppImage)
    shopt -u nullglob
    if [ "${#CANDIDATES[@]}" -eq 0 ]; then
        die "No AppImage file found. Searched: $SEARCH_GLOB"
    fi
    SOURCE=""
    SOURCE_MTIME=-1
    for candidate in "${CANDIDATES[@]}"; do
        if [ ! -f "$candidate" ]; then
            continue
        fi
        candidate_mtime="$(stat -c %Y -- "$candidate")"
        if [ "$candidate_mtime" -gt "$SOURCE_MTIME" ]; then
            SOURCE="$candidate"
            SOURCE_MTIME="$candidate_mtime"
        fi
    done
    if [ -z "$SOURCE" ]; then
        die "No AppImage file found. Searched: $SEARCH_GLOB"
    fi
fi

case "$SOURCE" in
    /*) ;;
    *) SOURCE="$PWD/$SOURCE" ;;
esac

# Run the safety checks before the script changes a destination.
if [ ! -f "$SOURCE" ]; then
    die "AppImage file does not exist: $SOURCE"
fi
if [ ! -r "$SOURCE" ]; then
    die "AppImage file is not readable: $SOURCE"
fi
check_destination_paths
if [ -L "$SYMLINK_PATH" ]; then
    symlink_target="$(readlink -- "$SYMLINK_PATH")"
    if [ "$symlink_target" != "$PAYLOAD" ]; then
        die "Symlink $SYMLINK_PATH points to $symlink_target. The script does not overwrite the symlink."
    fi
elif [ -e "$SYMLINK_PATH" ]; then
    die "File $SYMLINK_PATH exists and is not a symlink. The script does not overwrite the file."
fi
check_sudo_available

# Extract the integration files in a temporary directory.
TMP_WORK="$(mktemp -d)"
trap 'rm -rf -- "$TMP_WORK"' EXIT

extract_appimage_file() {
    local pattern="$1"
    if ! (cd "$TMP_WORK" && "$SOURCE" --appimage-extract "$pattern" >/dev/null 2>&1); then
        # The fallback copy handles an extraction failure.
        :
    fi
}

CHOSEN_FILE=""
choose_integration_file() {
    local extracted_file="$1"
    local fallback_file="$2"
    local file_name="$3"
    if [ -f "$extracted_file" ]; then
        CHOSEN_FILE="$extracted_file"
        return 0
    fi
    if [ -f "$fallback_file" ]; then
        CHOSEN_FILE="$fallback_file"
        return 0
    fi
    die "Integration file is missing: $file_name"
}

extract_appimage_file 'usr/share/applications/local.arae.flutterplay.desktop'
choose_integration_file "$TMP_WORK/squashfs-root/usr/share/applications/local.arae.flutterplay.desktop" "$REPO/data/local.arae.flutterplay.desktop" "local.arae.flutterplay.desktop"
DESKTOP_SRC="$CHOSEN_FILE"

extract_appimage_file 'usr/share/icons/hicolor/scalable/apps/local.arae.flutterplay.svg'
choose_integration_file "$TMP_WORK/squashfs-root/usr/share/icons/hicolor/scalable/apps/local.arae.flutterplay.svg" "$REPO/data/icons/local.arae.flutterplay.svg" "local.arae.flutterplay.svg"
ICON_SRC="$CHOSEN_FILE"

extract_appimage_file 'usr/share/metainfo/local.arae.flutterplay.metainfo.xml'
choose_integration_file "$TMP_WORK/squashfs-root/usr/share/metainfo/local.arae.flutterplay.metainfo.xml" "$REPO/data/local.arae.flutterplay.metainfo.xml" "local.arae.flutterplay.metainfo.xml"
METAINFO_SRC="$CHOSEN_FILE"

# Rewrite the Exec line in the desktop file.
REWRITTEN_DESKTOP="$TMP_WORK/local.arae.flutterplay.desktop"
cp -- "$DESKTOP_SRC" "$REWRITTEN_DESKTOP"

HAS_TRYEXEC=0
if grep -q '^TryExec=' "$REWRITTEN_DESKTOP"; then
    HAS_TRYEXEC=1
fi
INSERT_TRYEXEC=0
if [ "$HAS_TRYEXEC" -eq 0 ]; then
    INSERT_TRYEXEC=1
fi

PAYLOAD_PATH="$PAYLOAD" awk -v insert_tryexec="$INSERT_TRYEXEC" '
    BEGIN {
        payload = ENVIRON["PAYLOAD_PATH"]
        inserted = 0
    }
    /^Exec=/ {
        print "Exec=" payload " %U"
        if (insert_tryexec && !inserted) {
            print "TryExec=" payload
            inserted = 1
        }
        next
    }
    { print }
' "$REWRITTEN_DESKTOP" > "$TMP_WORK/local.arae.flutterplay.desktop.new"
mv -- "$TMP_WORK/local.arae.flutterplay.desktop.new" "$REWRITTEN_DESKTOP"

if ! grep -q '^Exec=' "$REWRITTEN_DESKTOP"; then
    die "Desktop file has no Exec line: local.arae.flutterplay.desktop"
fi

if command -v desktop-file-validate >/dev/null 2>&1; then
    if ! desktop-file-validate "$REWRITTEN_DESKTOP"; then
        die "Desktop file validation failed: local.arae.flutterplay.desktop"
    fi
fi

# Warn the user if the system has no FUSE device.
if [ ! -e /dev/fuse ]; then
    warn "/dev/fuse does not exist. The AppImage needs FUSE to run. Use --appimage-extract-and-run to run the AppImage without FUSE. Install the fuse3 package or the fuse package."
fi

# Install the payload file and the integration files.
"${SUDO_CMD[@]}" install -Dm0755 -- "$SOURCE" "$PAYLOAD"
"${SUDO_CMD[@]}" install -Dm0644 -- "$REWRITTEN_DESKTOP" "$DESKTOP_DEST"
"${SUDO_CMD[@]}" install -Dm0644 -- "$ICON_SRC" "$ICON_DEST"
"${SUDO_CMD[@]}" install -Dm0644 -- "$METAINFO_SRC" "$METAINFO_DEST"
"${SUDO_CMD[@]}" mkdir -p -- "$(dirname -- "$SYMLINK_PATH")"
"${SUDO_CMD[@]}" ln -sfn -- "$PAYLOAD" "$SYMLINK_PATH"

refresh_caches
print_summary
