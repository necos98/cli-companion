//! Il PC e' bloccato (schermata di accesso di Windows)?

/// `false` anche quando non si riesce a saperlo.
#[cfg(windows)]
pub(crate) fn screen_locked() -> bool {
    use windows_sys::Win32::System::RemoteDesktop::{
        WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW, WTS_CURRENT_SERVER_HANDLE,
        WTS_CURRENT_SESSION,
    };
    /// `WTS_SESSIONSTATE_LOCK`: la sessione e' bloccata (1: sbloccata, -1: non si sa).
    const LOCKED: i32 = 0;

    let mut buffer = std::ptr::null_mut();
    let mut bytes = 0u32;
    // SAFETY: la funzione scrive puntatore e dimensione; il buffer e' suo e si libera qui sotto.
    let read = unsafe {
        WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut buffer,
            &mut bytes,
        )
    };
    if read == 0 || buffer.is_null() {
        return false;
    }
    // SAFETY: con `Level` 1 il buffer, se e' abbastanza grande, contiene `WTSInfoExLevel1`.
    unsafe {
        let info = buffer.cast::<WTSINFOEXW>();
        let known = bytes as usize >= std::mem::size_of::<WTSINFOEXW>() && (*info).Level == 1;
        let locked = known && (*info).Data.WTSInfoExLevel1.SessionFlags == LOCKED;
        WTSFreeMemory(buffer.cast());
        locked
    }
}

#[cfg(not(windows))]
pub(crate) fn screen_locked() -> bool {
    false
}
