#!/usr/bin/env bash
# Only opt-in native tests may load the developer's private network profile.
if [[ "${NIM_NATIVE_TEST:-0}" == "1" ]]; then
  if [[ -f "$HOME/.config/nim-uikit-rust/native-test-env.sh" ]]; then
    source "$HOME/.config/nim-uikit-rust/native-test-env.sh"
  fi
  if [[ -z "${NIM_LBS_URLS:-}" && -z "${NIM_LINK_URL:-}" ]]; then
    echo "NIM_NATIVE_TEST requires a dedicated NIM_LBS_URLS or NIM_LINK_URL." >&2
    return 1 2>/dev/null || exit 1
  fi
fi
