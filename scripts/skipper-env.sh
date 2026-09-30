# Skipper 360 — intégration ASKPASS
# À sourcer depuis bash ou zsh.
# Les alias historiques : SKIPPER_LEGACY_ALIASES=1

if [ "${SKIPPER_LEGACY_ALIASES:-}" = "1" ]; then
    alias sudo='skipper run sudo'
    alias pacman='skipper run pacman'
    alias ssh='skipper run ssh'
    alias su='skipper run su'
else
    _skipper_askpass=$(command -v skipper-askpass 2>/dev/null || true)
    if [ -n "$_skipper_askpass" ]; then
        export SUDO_ASKPASS="$_skipper_askpass"
        export SSH_ASKPASS="$_skipper_askpass"
        export SSH_ASKPASS_REQUIRE=force
        sudo() {
            command sudo -A "$@"
        }
    fi
    unset _skipper_askpass
fi
