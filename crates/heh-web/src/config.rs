//! Project links. Everything a fork has to change lives here.

pub const REPOSITORY: &str = "https://github.com/NicoStellar0/libheh";
/// Address for switch requests by mail. While empty, only GitHub is offered.
pub const SWITCH_REQUEST_EMAIL: &str = "";

/// Board whose first firmware the page can write through a debug probe. The files
/// `firmware/<name>.heh` and `firmware/<name>-loader.bin`, in lower case, have to
/// lie next to the page. See `firmware/pack.sh`.
pub const FIRST_FLASH: &str = "HEH87";
