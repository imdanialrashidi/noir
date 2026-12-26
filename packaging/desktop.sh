# Shared paths for the per-user Linux desktop installation.
: "${HOME:?Set HOME to your home directory}"
case "$HOME" in /*) ;; *) echo 'HOME must be absolute' >&2; exit 1 ;; esac
case "${XDG_DATA_HOME:-}" in
    /*) data=$XDG_DATA_HOME ;;
    *) data=$HOME/.local/share ;;
esac
bin=$HOME/.local/bin/noir
apps=$data/applications
icons=$data/icons/hicolor

# Avoid replacing another tool called noir or deleting it on uninstall.
entry=$apps/noir.desktop
if [ -e "$bin" ] || [ -L "$bin" ] || [ -e "$entry" ]; then
    # The original installer predates the managed entry flag.
    if ! grep -Fqx 'X-NOIR-Managed=true' "$entry" 2>/dev/null &&
       ! grep -Fqx 'Comment=Develop photographs with cinematic color presets' "$entry" 2>/dev/null; then
        echo 'Found an unrelated noir executable or launcher. Leaving it unchanged.' >&2
        exit 1
    fi
fi

refresh_desktop() {
    if [ -d "$apps" ] && command -v update-desktop-database >/dev/null; then
        update-desktop-database "$apps" || echo 'Could not refresh Open With entries.' >&2
    fi
    if [ -d "$icons" ]; then
        touch "$icons"
        if command -v gtk-update-icon-cache >/dev/null; then
            gtk-update-icon-cache -q -t "$icons" || echo 'Could not refresh icon cache.' >&2
        fi
    fi
}
