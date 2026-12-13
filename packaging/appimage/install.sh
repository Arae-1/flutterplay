#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Installs the AppImage for the current user.
# Use the --system option to install the AppImage for all users.
# The script installs the payload file under a stable name.
# The script installs a desktop file, an icon file, and a metainfo file.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
INVOCATION_PWD="$PWD"

# Detect a copy in the repository layout.
# Use repository files only for a copy in the repository layout.
IN_REPO=0
REPO=""
if [ "$(basename -- "$SCRIPT_DIR")" = "appimage" ]; then
    if [ "$(basename -- "$(dirname -- "$SCRIPT_DIR")")" = "packaging" ]; then
        IN_REPO=1
        REPO="$(cd "$SCRIPT_DIR/../.." && pwd)"
    fi
fi

print_usage() {
    cat <<'EOF'
Usage: packaging/appimage/install.sh [--user | --system] [--uninstall] [--source-dir <dir>] [-h | --help] [path-to-AppImage]

Options:
  --user             Install for the current user. This mode is the default.
  --system           Install for all users. The script uses sudo.
  --uninstall        Remove the installed files.
  --source-dir <dir> Search the directory for an AppImage file to install.
                     Use --source-dir=<dir> or --source-dir <dir>.
  -h, --help         Show this help text.

Argument:
  path-to-AppImage
      AppImage file to install.

Source search:
  Give a file path, or give --source-dir, or give neither.
  Without both, the script searches these directories in this order:
  the script directory, the current directory, the repository dist
  directory (repository layout only), and the Downloads directory.
  The script copies the source file. The script does not move the source file.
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
SOURCE_DIR=""
SOURCE_DIR_GIVEN=0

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
        --source-dir)
            if [ "$SOURCE_DIR_GIVEN" -eq 1 ]; then
                usage_error "Give --source-dir at most once."
            fi
            if [ "$#" -lt 2 ]; then
                usage_error "Option --source-dir needs a directory value."
            fi
            case "$2" in
                -*)
                    usage_error "Option --source-dir needs a directory value."
                    ;;
            esac
            SOURCE_DIR="$2"
            SOURCE_DIR_GIVEN=1
            shift
            ;;
        --source-dir=*)
            if [ "$SOURCE_DIR_GIVEN" -eq 1 ]; then
                usage_error "Give --source-dir at most once."
            fi
            SOURCE_DIR="${1#--source-dir=}"
            if [ -z "$SOURCE_DIR" ]; then
                usage_error "Option --source-dir needs a directory value."
            fi
            SOURCE_DIR_GIVEN=1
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
if [ "$SOURCE_DIR_GIVEN" -eq 1 ] && [ "$SOURCE_GIVEN" -eq 1 ]; then
    usage_error "Give a file path or --source-dir. Do not give both."
fi
if [ "$SOURCE_DIR_GIVEN" -eq 1 ] && [ "$UNINSTALL" -eq 1 ]; then
    usage_error "Give --source-dir only for install. Do not give --source-dir with --uninstall."
fi

# Expand a leading tilde in the source directory.
# Make a relative source directory absolute.
if [ "$SOURCE_DIR_GIVEN" -eq 1 ]; then
    case "$SOURCE_DIR" in
        "~")
            SOURCE_DIR="${HOME:-$INVOCATION_PWD}"
            ;;
        "~/"*)
            SOURCE_DIR="${HOME:-$INVOCATION_PWD}/${SOURCE_DIR:2}"
            ;;
        /*)
            ;;
        *)
            SOURCE_DIR="$INVOCATION_PWD/$SOURCE_DIR"
            ;;
    esac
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

# Search a directory for an AppImage file.
# The function selects the newest file in each pattern class.
# The function ignores directories with an AppImage name.
FIND_RESULT=""
FIND_ALL=()
pick_newest_match() {
    local -n matches_ref="$1"
    local candidate=""
    local candidate_mtime=0
    local best_mtime=-1
    FIND_RESULT=""
    for candidate in "${matches_ref[@]}"; do
        if [ ! -f "$candidate" ]; then
            continue
        fi
        candidate_mtime="$(stat -c %Y -- "$candidate")"
        if [ "$candidate_mtime" -gt "$best_mtime" ]; then
            FIND_RESULT="$candidate"
            best_mtime="$candidate_mtime"
        fi
    done
}

find_in_dir() {
    local dir="$1"
    local allow_single_any="$2"
    local candidate=""
    local first_matches=()
    local second_matches=()
    local all_matches=()
    FIND_RESULT=""
    FIND_ALL=()
    if [ ! -d "$dir" ]; then
        return 0
    fi
    shopt -s nullglob nocaseglob
    first_matches=("$dir"/flutterplay-*-x86_64.AppImage)
    second_matches=("$dir"/flutterplay*.AppImage)
    all_matches=("$dir"/*.AppImage)
    shopt -u nullglob nocaseglob
    for candidate in "${all_matches[@]}"; do
        if [ -f "$candidate" ]; then
            FIND_ALL+=("$candidate")
        fi
    done
    pick_newest_match first_matches
    if [ -n "$FIND_RESULT" ]; then
        return 0
    fi
    pick_newest_match second_matches
    if [ -n "$FIND_RESULT" ]; then
        return 0
    fi
    if [ "$allow_single_any" -eq 1 ] && [ "${#FIND_ALL[@]}" -eq 1 ]; then
        FIND_RESULT="${FIND_ALL[0]}"
    fi
    return 0
}

SEARCH_DIRS=()
add_search_dir() {
    local dir="$1"
    local existing=""
    if [ -z "$dir" ]; then
        return 0
    fi
    for existing in "${SEARCH_DIRS[@]}"; do
        if [ "$existing" = "$dir" ]; then
            return 0
        fi
    done
    SEARCH_DIRS+=("$dir")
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

# Resolve the source AppImage file.
# A file path argument has the first precedence.
# The --source-dir option has the second precedence.
# The automatic search has the third precedence.
if [ "$SOURCE_GIVEN" -eq 1 ]; then
    :
elif [ "$SOURCE_DIR_GIVEN" -eq 1 ]; then
    if [ ! -d "$SOURCE_DIR" ]; then
        die "Source directory does not exist or is not a directory: $SOURCE_DIR"
    fi
    find_in_dir "$SOURCE_DIR" 1
    if [ -n "$FIND_RESULT" ]; then
        SOURCE="$FIND_RESULT"
    elif [ "${#FIND_ALL[@]}" -gt 0 ]; then
        printf 'Error: No AppImage file found in source directory: %s\n' "$SOURCE_DIR" >&2
        printf 'AppImage files in the directory:\n' >&2
        for listed_file in "${FIND_ALL[@]}"; do
            printf '  %s\n' "$listed_file" >&2
        done
        printf 'Pass an explicit AppImage file path to install a file from this directory.\n' >&2
        exit 1
    else
        die "No AppImage file found in source directory: $SOURCE_DIR"
    fi
else
    # Search the script directory first.
    # Search the current directory second.
    # Search the repository dist directory third.
    # Search the Downloads directory last.
    add_search_dir "$SCRIPT_DIR"
    add_search_dir "$INVOCATION_PWD"
    if [ "$IN_REPO" -eq 1 ]; then
        add_search_dir "$REPO/dist"
    fi
    DOWNLOADS_DIR=""
    if [ -n "${XDG_DOWNLOAD_DIR:-}" ]; then
        DOWNLOADS_DIR="$XDG_DOWNLOAD_DIR"
        case "$DOWNLOADS_DIR" in
            /*) ;;
            *) DOWNLOADS_DIR="$INVOCATION_PWD/$DOWNLOADS_DIR" ;;
        esac
    else
        if command -v xdg-user-dir >/dev/null 2>&1; then
            XDG_DOWNLOAD_CANDIDATE="$(xdg-user-dir DOWNLOAD 2>/dev/null || true)"
            case "$XDG_DOWNLOAD_CANDIDATE" in
                /*) DOWNLOADS_DIR="$XDG_DOWNLOAD_CANDIDATE" ;;
            esac
        fi
        if [ -z "$DOWNLOADS_DIR" ] && [ -n "${HOME:-}" ]; then
            DOWNLOADS_DIR="$HOME/Downloads"
        fi
    fi
    add_search_dir "$DOWNLOADS_DIR"

    SOURCE=""
    for search_dir in "${SEARCH_DIRS[@]}"; do
        find_in_dir "$search_dir" 0
        if [ -n "$FIND_RESULT" ]; then
            SOURCE="$FIND_RESULT"
            break
        fi
    done
    if [ -z "$SOURCE" ]; then
        printf 'Error: No AppImage file found. Searched directories:\n' >&2
        for search_dir in "${SEARCH_DIRS[@]}"; do
            printf '  %s\n' "$search_dir" >&2
        done
        printf 'Pass a file path argument, or pass --source-dir=<dir>.\n' >&2
        exit 1
    fi
fi

case "$SOURCE" in
    /*) ;;
    *) SOURCE="$INVOCATION_PWD/$SOURCE" ;;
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

# Use repository fallback files only in the repository layout.
FALLBACK_DESKTOP=""
FALLBACK_ICON=""
FALLBACK_METAINFO=""
if [ "$IN_REPO" -eq 1 ]; then
    FALLBACK_DESKTOP="$REPO/data/local.arae.flutterplay.desktop"
    FALLBACK_ICON="$REPO/data/icons/local.arae.flutterplay.svg"
    FALLBACK_METAINFO="$REPO/data/local.arae.flutterplay.metainfo.xml"
fi

extract_appimage_file 'usr/share/applications/local.arae.flutterplay.desktop'
choose_integration_file "$TMP_WORK/squashfs-root/usr/share/applications/local.arae.flutterplay.desktop" "$FALLBACK_DESKTOP" "local.arae.flutterplay.desktop"
DESKTOP_SRC="$CHOSEN_FILE"

extract_appimage_file 'usr/share/icons/hicolor/scalable/apps/local.arae.flutterplay.svg'
choose_integration_file "$TMP_WORK/squashfs-root/usr/share/icons/hicolor/scalable/apps/local.arae.flutterplay.svg" "$FALLBACK_ICON" "local.arae.flutterplay.svg"
ICON_SRC="$CHOSEN_FILE"

extract_appimage_file 'usr/share/metainfo/local.arae.flutterplay.metainfo.xml'
choose_integration_file "$TMP_WORK/squashfs-root/usr/share/metainfo/local.arae.flutterplay.metainfo.xml" "$FALLBACK_METAINFO" "local.arae.flutterplay.metainfo.xml"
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
