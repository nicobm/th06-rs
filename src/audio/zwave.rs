#![allow(non_snake_case)]
//! `src/zwave.hpp` / `src/zwave.cpp` — Microsoft's DirectSound framework as
//! used by th06 (`CSoundManager`, `CSound`, `CStreamingSound`, `CWaveFile`).
//!
//! Class/struct names, field order and control flow follow the C++ source.
//! COM calls go through the inert objects in [`crate::audio::dsound_shim`].

use crate::audio::dsound_shim::*;
use crate::compat::{
    c_void, failed, mmio_fourcc, BOOL, DWORD, E_FAIL, FALSE, HANDLE, HRESULT, HWND, LONG, S_FALSE,
    S_OK, TRUE,
};
use std::ptr::{null, null_mut};

pub const WAVEFILE_READ: DWORD = 1;
pub const WAVEFILE_WRITE: DWORD = 2;

/// `DSUtil_StopSound(s)`
pub fn DSUtil_StopSound(s: Option<&mut CSound>) {
    if let Some(s) = s {
        s.Stop();
    }
}

/// `DSUtil_PlaySound(s)`
pub fn DSUtil_PlaySound(s: Option<&mut CSound>) {
    if let Some(s) = s {
        s.Play(0, 0);
    }
}

/// `DSUtil_PlaySoundLooping(s)`
pub fn DSUtil_PlaySoundLooping(s: Option<&mut CSound>) {
    if let Some(s) = s {
        s.Play(0, DSBPLAY_LOOPING);
    }
}

/// `DXTRACE_ERR` only emits a debug message and then returns the HRESULT.
fn dxtrace_err(name: &str, hr: HRESULT) -> HRESULT {
    crate::debug_print!("DXTRACE_ERR({name}) failed: {hr:#x}");
    hr
}

fn dxtrace_err_no_msgbox(name: &str, hr: HRESULT) -> HRESULT {
    crate::debug_print!("DXTRACE_ERR_NOMSGBOX({name}) failed: {hr:#x}");
    hr
}

fn rand() -> i32 {
    // TODO(port): MSVCRT `rand()`. A tiny LCG keeps GetFreeBuffer's fallback
    // deterministic without depending on a crt or an external crate.
    use std::sync::atomic::{AtomicU32, Ordering};
    static STATE: AtomicU32 = AtomicU32::new(1);
    let state = STATE.load(Ordering::Relaxed);
    STATE.store(
        state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223),
        Ordering::Relaxed,
    );
    ((state >> 16) & 0x7fff) as i32
}

// ---------------------------------------------------------------------------
// WAV header parsing helpers
// ---------------------------------------------------------------------------

fn read_u32_le(bytes: &[u8], at: usize) -> DWORD {
    DWORD::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn read_u16_le(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

/// Parses the `sizeof(PCMWAVEFORMAT)` (16) bytes read from a `fmt ` chunk.
#[must_use]
pub fn parse_pcm_wave_format(raw: &[u8]) -> Option<PCMWAVEFORMAT> {
    if raw.len() < std::mem::size_of::<PCMWAVEFORMAT>() {
        return None;
    }
    Some(PCMWAVEFORMAT {
        wf: WAVEFORMAT {
            wFormatTag: read_u16_le(raw, 0),
            nChannels: read_u16_le(raw, 2),
            nSamplesPerSec: read_u32_le(raw, 4),
            nAvgBytesPerSec: read_u32_le(raw, 8),
            nBlockAlign: read_u16_le(raw, 12),
        },
        wBitsPerSample: read_u16_le(raw, 14),
    })
}

/// The result of scanning a complete in-memory RIFF/WAVE image for `fmt `.
#[derive(Debug)]
pub struct WaveFmt<'a> {
    pub pcm: PCMWAVEFORMAT,
    /// Bytes after the 16-byte `PCMWAVEFORMAT` (the `cbSize` word is excluded).
    pub extra: &'a [u8],
}

/// Mirrors the checks in `CWaveFile::ReadMMIO` without going through `mmio`:
/// verifies the RIFF/WAVE header, finds `fmt ` and decodes its `cbSize` tail.
#[must_use]
pub fn parse_wave_fmt_chunk(bytes: &[u8]) -> Option<WaveFmt<'_>> {
    if bytes.len() < 12
        || read_u32_le(bytes, 0) != FOURCC_RIFF
        || read_u32_le(bytes, 8) != FOURCC_WAVE
    {
        return None;
    }
    let end = (8u64 + read_u32_le(bytes, 4) as u64).min(bytes.len() as u64) as usize;
    let mut pos = 12usize;
    while pos + 8 <= end {
        let ckid = read_u32_le(bytes, pos);
        let size = read_u32_le(bytes, pos + 4) as usize;
        let data = pos + 8;
        if data + size > end {
            return None;
        }
        if ckid == FOURCC_FMT {
            let chunk = &bytes[data..data + size];
            let pcm = parse_pcm_wave_format(chunk)?;
            let extra = if pcm.wf.wFormatTag == WAVE_FORMAT_PCM {
                &chunk[16..16]
            } else {
                if chunk.len() < 18 {
                    return None;
                }
                let cb = read_u16_le(chunk, 16) as usize;
                if chunk.len() < 18 + cb {
                    return None;
                }
                &chunk[18..18 + cb]
            };
            return Some(WaveFmt { pcm, extra });
        }
        pos = data + size + (size & 1);
    }
    None
}

/// The `new CHAR[sizeof(WAVEFORMATEX) + cbExtraBytes]` allocation from
/// `ReadMMIO`. Free it with [`free_waveformatex`].
#[must_use]
pub fn alloc_waveformatex(pcm: &PCMWAVEFORMAT, extra: &[u8]) -> *mut WAVEFORMATEX {
    let total = std::mem::size_of::<WAVEFORMATEX>() + extra.len();
    let mut bytes = vec![0u8; total];
    let wfx = WAVEFORMATEX {
        wFormatTag: pcm.wf.wFormatTag,
        nChannels: pcm.wf.nChannels,
        nSamplesPerSec: pcm.wf.nSamplesPerSec,
        nAvgBytesPerSec: pcm.wf.nAvgBytesPerSec,
        nBlockAlign: pcm.wf.nBlockAlign,
        wBitsPerSample: pcm.wBitsPerSample,
        cbSize: extra.len() as u16,
    };
    // SAFETY: `bytes` is at least `size_of::<WAVEFORMATEX>()` long.
    unsafe {
        std::ptr::write(bytes.as_mut_ptr().cast::<WAVEFORMATEX>(), wfx);
        if !extra.is_empty() {
            let tail = bytes.as_mut_ptr().add(std::mem::size_of::<WAVEFORMATEX>());
            std::ptr::copy_nonoverlapping(extra.as_ptr(), tail, extra.len());
        }
    }
    let ptr = bytes.as_mut_ptr();
    std::mem::forget(bytes);
    ptr.cast::<WAVEFORMATEX>()
}

/// Frees an allocation made by [`alloc_waveformatex`].
pub fn free_waveformatex(p: *mut WAVEFORMATEX) {
    if p.is_null() {
        return;
    }
    // SAFETY: `p` came from `alloc_waveformatex`; its `cbSize` gives back the
    // same `Vec<u8>` length that was leaked there.
    unsafe {
        let len = std::mem::size_of::<WAVEFORMATEX>() + (*p).cbSize as usize;
        drop(Vec::from_raw_parts(p.cast::<u8>(), len, len));
    }
}

// ---------------------------------------------------------------------------
// class CSoundManager
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct CSoundManager {
    pub m_pDS: Option<Box<DirectSound8>>,
}

impl Default for CSoundManager {
    fn default() -> Self {
        Self::new()
    }
}

impl CSoundManager {
    #[must_use]
    pub const fn new() -> Self {
        Self { m_pDS: None }
    }

    pub fn Initialize(
        &mut self,
        hWnd: HWND,
        dwCoopLevel: DWORD,
        dwPrimaryChannels: DWORD,
        dwPrimaryFreq: DWORD,
        dwPrimaryBitRate: DWORD,
    ) -> HRESULT {
        let mut hr;

        self.m_pDS = None;

        // TODO(port): DirectSoundCreate8 no longer opens a device.
        hr = direct_sound_create8(null(), &mut self.m_pDS, null_mut());
        if failed(hr) {
            return dxtrace_err("DirectSoundCreate8", hr);
        }

        let Some(ds) = self.m_pDS.as_deref_mut() else {
            return CO_E_NOTINITIALIZED;
        };
        hr = ds.SetCooperativeLevel(hWnd, dwCoopLevel);
        if failed(hr) {
            return dxtrace_err("SetCooperativeLevel", hr);
        }

        // The original discards this HRESULT and always reports S_OK.
        self.SetPrimaryBufferFormat(dwPrimaryChannels, dwPrimaryFreq, dwPrimaryBitRate);

        S_OK
    }

    #[must_use]
    pub fn GetDirectSound(&self) -> Option<Box<DirectSound8>> {
        self.m_pDS.as_ref().map(|_| Box::new(DirectSound8))
    }

    pub fn SetPrimaryBufferFormat(
        &mut self,
        dwPrimaryChannels: DWORD,
        dwPrimaryFreq: DWORD,
        dwPrimaryBitRate: DWORD,
    ) -> HRESULT {
        let mut pDSBPrimary: Option<Box<DirectSoundBuffer>> = None;

        let Some(ds) = self.m_pDS.as_deref() else {
            return CO_E_NOTINITIALIZED;
        };

        let mut dsbd = DSBUFFERDESC::default();
        dsbd.dwSize = std::mem::size_of::<DSBUFFERDESC>() as DWORD;
        dsbd.dwFlags = DSBCAPS_PRIMARYBUFFER;
        dsbd.dwBufferBytes = 0;
        dsbd.lpwfxFormat = null_mut();

        let hr = ds.create_sound_buffer_box(&dsbd, &mut pDSBPrimary);
        if failed(hr) {
            return dxtrace_err("CreateSoundBuffer", hr);
        }

        let mut wfx = WAVEFORMATEX::default();
        wfx.wFormatTag = WAVE_FORMAT_PCM;
        wfx.nChannels = dwPrimaryChannels as u16;
        wfx.nSamplesPerSec = dwPrimaryFreq;
        wfx.wBitsPerSample = dwPrimaryBitRate as u16;
        wfx.nBlockAlign = wfx.wBitsPerSample / 8 * wfx.nChannels;
        wfx.nAvgBytesPerSec = wfx.nSamplesPerSec * wfx.nBlockAlign as DWORD;

        let Some(mut primary) = pDSBPrimary else {
            return E_FAIL;
        };
        let hr = primary.SetFormat(&wfx);
        if failed(hr) {
            return dxtrace_err("SetFormat", hr);
        }

        S_OK
    }

    pub fn Create(
        &mut self,
        ppSound: *mut *mut CSound,
        strWaveFileName: LPTSTR,
        dwCreationFlags: DWORD,
        guid3DAlgorithm: GUID,
        dwNumBuffers: DWORD,
    ) -> HRESULT {
        let Some(ds) = self.m_pDS.as_deref() else {
            return CO_E_NOTINITIALIZED;
        };
        let count = dwNumBuffers as usize;
        let mut apDSBuffer: Vec<Option<Box<DirectSoundBuffer>>> = Vec::with_capacity(count);
        for _ in 0..count {
            apDSBuffer.push(None);
        }
        let mut pWaveFile = Box::new(CWaveFile::new());

        pWaveFile.Open(strWaveFileName, null_mut(), WAVEFILE_READ);
        let dwDSBufferSize = pWaveFile.GetSize();

        let mut dsbd = DSBUFFERDESC::default();
        dsbd.dwSize = std::mem::size_of::<DSBUFFERDESC>() as DWORD;
        dsbd.dwFlags = dwCreationFlags;
        dsbd.dwBufferBytes = dwDSBufferSize;
        dsbd.guid3DAlgorithm = guid3DAlgorithm;
        dsbd.lpwfxFormat = pWaveFile.m_pwfx;

        ds.create_sound_buffer_box(&dsbd, &mut apDSBuffer[0]);
        for i in 1..count {
            let src = apDSBuffer[0].as_deref();
            let mut dup = None;
            ds.duplicate_sound_buffer_box(src, &mut dup);
            apDSBuffer[i] = dup;
        }
        // SAFETY: `ppSound` is a valid out parameter supplied by the caller.
        unsafe {
            *ppSound = Box::into_raw(Box::new(CSound::new(
                apDSBuffer,
                dwDSBufferSize,
                dwNumBuffers,
                Some(pWaveFile),
            )));
        }

        S_OK
    }

    pub fn CreateFromMemory(
        &mut self,
        ppSound: *mut *mut CSound,
        pbData: *mut u8,
        ulDataSize: ULONG,
        pwfx: LPWAVEFORMATEX,
        dwCreationFlags: DWORD,
        guid3DAlgorithm: GUID,
        dwNumBuffers: DWORD,
    ) -> HRESULT {
        let Some(ds) = self.m_pDS.as_deref() else {
            return CO_E_NOTINITIALIZED;
        };
        let count = dwNumBuffers as usize;
        let mut apDSBuffer: Vec<Option<Box<DirectSoundBuffer>>> = Vec::with_capacity(count);
        for _ in 0..count {
            apDSBuffer.push(None);
        }
        let mut pWaveFile = Box::new(CWaveFile::new());

        pWaveFile.OpenFromMemory(pbData, ulDataSize, pwfx, WAVEFILE_READ);

        let mut dsbd = DSBUFFERDESC::default();
        dsbd.dwSize = std::mem::size_of::<DSBUFFERDESC>() as DWORD;
        dsbd.dwFlags = dwCreationFlags;
        dsbd.dwBufferBytes = ulDataSize;
        dsbd.guid3DAlgorithm = guid3DAlgorithm;
        dsbd.lpwfxFormat = pwfx;

        ds.create_sound_buffer_box(&dsbd, &mut apDSBuffer[0]);
        for i in 1..count {
            let src = apDSBuffer[0].as_deref();
            let mut dup = None;
            ds.duplicate_sound_buffer_box(src, &mut dup);
            apDSBuffer[i] = dup;
        }
        // SAFETY: `ppSound` is a valid out parameter supplied by the caller.
        unsafe {
            *ppSound = Box::into_raw(Box::new(CSound::new(
                apDSBuffer,
                ulDataSize,
                dwNumBuffers,
                Some(pWaveFile),
            )));
        }

        S_OK
    }

    pub fn CreateStreaming(
        &mut self,
        ppStreamingSound: &mut Option<Box<CStreamingSound>>,
        strWaveFileName: LPTSTR,
        dwCreationFlags: DWORD,
        guid3DAlgorithm: GUID,
        dwNotifyCount: DWORD,
        dwNotifySize: DWORD,
        hNotifyEvent: HANDLE,
    ) -> HRESULT {
        let Some(ds) = self.m_pDS.as_deref() else {
            return CO_E_NOTINITIALIZED;
        };

        let mut pDSBuffer: Option<Box<DirectSoundBuffer>> = None;
        let mut pDSNotify: LPDIRECTSOUNDNOTIFY = null_mut();
        let mut pWaveFile = Box::new(CWaveFile::new());
        let count = dwNotifyCount as usize;
        let mut aPosNotify: Vec<DSBPOSITIONNOTIFY> = Vec::new();
        let hr;

        pWaveFile.Open(strWaveFileName, null_mut(), WAVEFILE_READ);

        let dwDSBufferSize = dwNotifySize * dwNotifyCount;

        let mut dsbd = DSBUFFERDESC::default();
        dsbd.dwSize = std::mem::size_of::<DSBUFFERDESC>() as DWORD;
        dsbd.dwFlags = dwCreationFlags
            | DSBCAPS_CTRLPOSITIONNOTIFY
            | DSBCAPS_GLOBALFOCUS
            | DSBCAPS_GETCURRENTPOSITION2
            | DSBCAPS_CTRLVOLUME
            | DSBCAPS_LOCSOFTWARE;
        dsbd.dwBufferBytes = dwDSBufferSize;
        dsbd.guid3DAlgorithm = guid3DAlgorithm;
        dsbd.lpwfxFormat = pWaveFile.m_pwfx;

        let create_hr = ds.create_sound_buffer_box(&dsbd, &mut pDSBuffer);
        if failed(create_hr) {
            return E_FAIL;
        }
        let Some(mut ds_buf) = pDSBuffer else {
            return E_FAIL;
        };

        let qi_hr = ds_buf.QueryInterface(
            IID_IDirectSoundNotify,
            (&mut pDSNotify as *mut LPDIRECTSOUNDNOTIFY).cast::<*mut c_void>(),
        );
        if failed(qi_hr) {
            return E_FAIL;
        }

        if aPosNotify.try_reserve_exact(count).is_err() {
            safe_release(&mut pDSNotify);
            return E_OUTOFMEMORY;
        }
        for i in 0..count {
            aPosNotify.push(DSBPOSITIONNOTIFY {
                dwOffset: (dwNotifySize * i as DWORD) + dwNotifySize - 1,
                hEventNotify: hNotifyEvent,
            });
        }

        // SAFETY: `pDSNotify` is live and `aPosNotify` has `count` entries.
        hr = unsafe { (*pDSNotify).SetNotificationPositions(dwNotifyCount, aPosNotify.as_ptr()) };
        if failed(hr) {
            safe_release(&mut pDSNotify);
            aPosNotify.clear();
            return E_FAIL;
        }

        safe_release(&mut pDSNotify);
        aPosNotify.clear();

        *ppStreamingSound = Some(Box::new(CStreamingSound::new(
            ds_buf,
            dwDSBufferSize,
            Some(pWaveFile),
            dwNotifySize,
        )));

        S_OK
    }
}

impl Drop for CSoundManager {
    fn drop(&mut self) {
        self.m_pDS = None;
    }
}

// ---------------------------------------------------------------------------
// class CSound
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct CSound {
    pub m_apDSBuffer: Vec<Option<Box<DirectSoundBuffer>>>,
    pub m_dwDSBufferSize: DWORD,
    pub m_pWaveFile: Option<Box<CWaveFile>>,
    pub m_dwNumBuffers: DWORD,

    // th06 extensions for fadeout
    pub m_dwCurFadeoutProgress: i32,
    pub m_dwTotalFadeout: i32,
    pub m_dwIsFadingOut: BOOL,
}

impl CSound {
    #[must_use]
    pub fn new(
        mut apDSBuffer: Vec<Option<Box<DirectSoundBuffer>>>,
        dwDSBufferSize: DWORD,
        dwNumBuffers: DWORD,
        pWaveFile: Option<Box<CWaveFile>>,
    ) -> Self {
        let count = dwNumBuffers as usize;
        apDSBuffer.resize_with(count, || None);

        let mut sound = Self {
            m_apDSBuffer: apDSBuffer,
            m_dwDSBufferSize: dwDSBufferSize,
            m_pWaveFile: pWaveFile,
            m_dwNumBuffers: dwNumBuffers,
            m_dwCurFadeoutProgress: 0,
            m_dwTotalFadeout: 0,
            m_dwIsFadingOut: FALSE,
        };

        sound.fill_buffer_slot(0, FALSE);

        // Make DirectSound do pre-processing on sound effects.
        for slot in &mut sound.m_apDSBuffer {
            if let Some(buffer) = slot.as_deref_mut() {
                buffer.SetCurrentPosition(0);
            }
        }

        sound
    }

    /// The original assumes a valid wave file format; guard against the
    /// failed `Open` case so a missing WAV cannot dereference null here.
    fn fill_byte(&self) -> u8 {
        let Some(wave) = self.m_pWaveFile.as_deref() else {
            return 0;
        };
        // SAFETY: `m_pwfx` may still be null when CWaveFile::Open failed, in
        // which case we fall back to 0.
        unsafe {
            let pwfx = wave.m_pwfx;
            if pwfx.is_null() || (*pwfx).wBitsPerSample != 8 {
                0
            } else {
                128
            }
        }
    }

    pub fn fill_buffer_slot(&mut self, index: usize, bRepeatWavIfBufferLarger: BOOL) -> HRESULT {
        let fill = self.fill_byte();
        let buffer_size = self.m_dwDSBufferSize as usize;
        let Some(Some(pDSB)) = self.m_apDSBuffer.get_mut(index) else {
            return CO_E_NOTINITIALIZED;
        };
        let mut dwWavDataRead: DWORD = 0;

        let mut hr = Self::restore_buffer_ref(pDSB, None);
        if failed(hr) {
            return dxtrace_err("RestoreBuffer", hr);
        }

        let Some(wave) = self.m_pWaveFile.as_deref_mut() else {
            return CO_E_NOTINITIALIZED;
        };
        wave.ResetFile(false);

        let locked_len = buffer_size.min(pDSB.data.len());
        hr = wave.Read(pDSB.data.as_mut_ptr(), locked_len as DWORD, &mut dwWavDataRead);
        if failed(hr) {
            return dxtrace_err("Read", hr);
        }

        if dwWavDataRead == 0 {
            pDSB.data[..locked_len].fill(fill);
        } else if (dwWavDataRead as usize) < locked_len {
            if bRepeatWavIfBufferLarger != 0 {
                let mut dwReadSoFar = dwWavDataRead as usize;
                while dwReadSoFar < locked_len {
                    hr = wave.ResetFile(false);
                    if failed(hr) {
                        return dxtrace_err("ResetFile", hr);
                    }
                    hr = wave.Read(
                        pDSB.data[dwReadSoFar..locked_len].as_mut_ptr(),
                        (locked_len - dwReadSoFar) as DWORD,
                        &mut dwWavDataRead,
                    );
                    if failed(hr) {
                        return dxtrace_err("Read", hr);
                    }
                    dwReadSoFar = dwReadSoFar.wrapping_add(dwWavDataRead as usize);
                    if dwWavDataRead == 0 {
                        break;
                    }
                }
            } else {
                pDSB.data[dwWavDataRead as usize..locked_len].fill(fill);
            }
        }

        S_OK
    }

    pub fn restore_buffer_ref(
        pDSB: &mut DirectSoundBuffer,
        mut pbWasRestored: Option<&mut BOOL>,
    ) -> HRESULT {
        if let Some(ref mut restored) = pbWasRestored {
            **restored = FALSE;
        }

        let mut dwStatus: DWORD = 0;
        let mut hr = pDSB.GetStatus(&mut dwStatus);
        if failed(hr) {
            return dxtrace_err("GetStatus", hr);
        }

        if (dwStatus & DSBSTATUS_BUFFERLOST) != 0 {
            // Since the app could have just been activated, DirectSound may not
            // be giving us control yet; sleep and retry as the original does.
            loop {
                hr = pDSB.Restore();
                if hr == DSERR_BUFFERLOST {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                // The C++ `while (hr = pDSB->Restore())` calls Restore again.
                hr = pDSB.Restore();
                if hr == 0 {
                    break;
                }
            }

            if let Some(restored) = pbWasRestored {
                *restored = TRUE;
            }
            S_OK
        } else {
            S_FALSE
        }
    }

    #[must_use]
    fn get_free_buffer_index(&self) -> Option<usize> {
        let count = self.m_apDSBuffer.len();
        if count == 0 {
            return None;
        }
        for (i, slot) in self.m_apDSBuffer.iter().enumerate() {
            if let Some(buffer) = slot.as_deref() {
                let mut dwStatus = 0;
                buffer.GetStatus(&mut dwStatus);
                if (dwStatus & DSBSTATUS_PLAYING) == 0 {
                    return Some(i);
                }
            } else {
                return Some(i);
            }
        }
        Some((rand() as usize) % count)
    }

    #[must_use]
    pub fn GetFreeBuffer(&mut self) -> Option<&mut DirectSoundBuffer> {
        let idx = self.get_free_buffer_index()?;
        self.m_apDSBuffer[idx].as_deref_mut()
    }

    #[must_use]
    pub fn GetBuffer(&mut self, dwIndex: DWORD) -> Option<&mut DirectSoundBuffer> {
        self.m_apDSBuffer
            .get_mut(dwIndex as usize)
            .and_then(|s| s.as_deref_mut())
    }

    pub fn Get3DBufferInterface(
        &mut self,
        dwIndex: DWORD,
        ppDS3DBuffer: *mut LPDIRECTSOUND3DBUFFER,
    ) -> HRESULT {
        if self.m_apDSBuffer.is_empty() {
            return CO_E_NOTINITIALIZED;
        }
        if dwIndex as usize >= self.m_apDSBuffer.len() {
            return E_INVALIDARG;
        }

        if !ppDS3DBuffer.is_null() {
            // SAFETY: the out param is writable.
            unsafe { *ppDS3DBuffer = null_mut() };
        }

        let Some(buffer) = self.m_apDSBuffer[dwIndex as usize].as_deref_mut() else {
            return CO_E_NOTINITIALIZED;
        };
        buffer.QueryInterface(
            IID_IDirectSound3DBuffer,
            (ppDS3DBuffer as *mut LPDIRECTSOUND3DBUFFER).cast::<*mut c_void>(),
        )
    }

    pub fn Play(&mut self, dwPriority: DWORD, dwFlags: DWORD) -> HRESULT {
        let Some(idx) = self.get_free_buffer_index() else {
            return dxtrace_err("GetFreeBuffer", E_FAIL);
        };
        let Some(pDSB) = self.m_apDSBuffer[idx].as_deref_mut() else {
            return dxtrace_err("GetFreeBuffer", E_FAIL);
        };

        let mut bRestored: BOOL = FALSE;
        let mut hr = Self::restore_buffer_ref(pDSB, Some(&mut bRestored));
        if failed(hr) {
            return dxtrace_err("RestoreBuffer", hr);
        }

        if bRestored != 0 {
            hr = self.fill_buffer_slot(idx, FALSE);
            if failed(hr) {
                return dxtrace_err("FillBufferWithSound", hr);
            }
            self.Reset();
        }

        self.m_dwIsFadingOut = FALSE;
        self.m_dwCurFadeoutProgress = 0;
        self.m_dwTotalFadeout = 0;

        self.m_apDSBuffer[idx]
            .as_deref_mut()
            .map_or(E_FAIL, |b| b.Play(0, dwPriority, dwFlags))
    }

    pub fn Stop(&mut self) -> HRESULT {
        if self.m_apDSBuffer.is_empty() {
            return CO_E_NOTINITIALIZED;
        }

        let mut hr: HRESULT = 0;
        crate::debug_print!("CSound::Stop ");

        for (i, slot) in self.m_apDSBuffer.iter_mut().enumerate() {
            crate::debug_print!("{} ", i);
            if let Some(buffer) = slot.as_deref_mut() {
                hr |= buffer.Stop();
            }
        }

        crate::debug_print!("\n");
        self.m_dwIsFadingOut = FALSE;

        hr
    }

    pub fn Reset(&mut self) -> HRESULT {
        if self.m_apDSBuffer.is_empty() {
            return CO_E_NOTINITIALIZED;
        }

        let mut hr: HRESULT = 0;
        for slot in &mut self.m_apDSBuffer {
            if let Some(buffer) = slot.as_deref_mut() {
                hr |= buffer.SetCurrentPosition(0);
            }
        }
        hr
    }

    #[must_use]
    pub fn IsSoundPlaying(&self) -> BOOL {
        let mut bIsPlaying: BOOL = FALSE;

        for slot in &self.m_apDSBuffer {
            if let Some(buffer) = slot.as_deref() {
                let mut dwStatus = 0;
                buffer.GetStatus(&mut dwStatus);
                bIsPlaying |= ((dwStatus & DSBSTATUS_PLAYING) != 0) as BOOL;
            }
        }

        bIsPlaying
    }

    #[must_use]
    pub fn GetWaveFile(&mut self) -> Option<&mut CWaveFile> {
        self.m_pWaveFile.as_deref_mut()
    }
}

// ---------------------------------------------------------------------------
// class CStreamingSound : public CSound
// ---------------------------------------------------------------------------

/// `CSound` is the first field so the in-memory layout matches C++ inheritance.
#[repr(C)]
pub struct CStreamingSound {
    pub base: CSound,
    pub m_dwLastPlayPos: DWORD,
    pub m_dwPlayProgress: DWORD,
    pub m_dwNotifySize: DWORD,
    pub m_dwNextWriteOffset: DWORD,
    pub m_bFillNextNotificationWithSilence: BOOL,
}

impl CStreamingSound {
    #[must_use]
    pub fn new(
        pDSBuffer: Box<DirectSoundBuffer>,
        dwDSBufferSize: DWORD,
        pWaveFile: Option<Box<CWaveFile>>,
        dwNotifySize: DWORD,
    ) -> Self {
        Self {
            base: CSound::new(vec![Some(pDSBuffer)], dwDSBufferSize, 1, pWaveFile),
            m_dwLastPlayPos: 0,
            m_dwPlayProgress: 0,
            m_dwNotifySize: dwNotifySize,
            m_dwNextWriteOffset: 0,
            m_bFillNextNotificationWithSilence: FALSE,
        }
    }

    pub fn UpdateFadeOut(&mut self) -> HRESULT {
        if self.base.m_dwIsFadingOut != 0 {
            self.base.m_dwCurFadeoutProgress = self.base.m_dwCurFadeoutProgress.wrapping_sub(1);
            if self.base.m_dwCurFadeoutProgress <= 0 {
                self.base.m_dwIsFadingOut = FALSE;
                if let Some(buffer) = self.base.GetBuffer(0) {
                    buffer.Stop();
                }
                return 1;
            }
            let total = self.base.m_dwTotalFadeout;
            if total != 0 {
                let vol = (self.base.m_dwCurFadeoutProgress.wrapping_mul(5000) / total) - 5000;
                if let Some(buffer) = self.base.GetBuffer(0) {
                    let _res = buffer.SetVolume(vol);
                }
            }
        }
        0
    }

    /// #pragma var_order(dwDSLockedBufferSize2, pDSLockedBuffer,
    /// dwBytesWrittenToBuffer, pDSLockedBuffer2, bRestored, dwPlayDelta, hr,
    /// dwDSLockedBufferSize, dwCurrentPlayPos)
    pub fn HandleWaveStreamNotification(&mut self, bLoopedPlay: BOOL) -> HRESULT {
        let mut dwCurrentPlayPos: DWORD = 0;
        let dwPlayDelta: DWORD;
        let mut dwBytesWrittenToBuffer: DWORD = 0;

        if self.base.m_apDSBuffer.is_empty() || self.base.m_pWaveFile.is_none() {
            return CO_E_NOTINITIALIZED;
        }

        // Restore the buffer if it was lost.
        let mut bRestored: BOOL = FALSE;
        let mut hr = {
            let Some(buf) = self.base.GetBuffer(0) else {
                return CO_E_NOTINITIALIZED;
            };
            CSound::restore_buffer_ref(buf, Some(&mut bRestored))
        };
        if failed(hr) {
            crate::debug_print!("error : RestoreBuffer in HandleWaveStreamNotification\n");
            return dxtrace_err("RestoreBuffer", hr);
        }

        if bRestored != 0 {
            hr = self.base.fill_buffer_slot(0, FALSE);
            if failed(hr) {
                crate::debug_print!(
                    "error : FillBufferWithSound in HandleWaveStreamNotification\n"
                );
                return dxtrace_err("FillBufferWithSound", hr);
            }
            return S_OK;
        }

        let Some(Some(buf)) = self.base.m_apDSBuffer.get_mut(0) else {
            return CO_E_NOTINITIALIZED;
        };
        let start = (self.m_dwNextWriteOffset as usize).min(buf.data.len());
        let dwDSLockedBufferSize = (self.m_dwNotifySize as usize).min(buf.data.len() - start);
        let locked = &mut buf.data[start..start + dwDSLockedBufferSize];

        let Some(wave) = self.base.m_pWaveFile.as_deref_mut() else {
            return CO_E_NOTINITIALIZED;
        };
        // SAFETY: `wave.m_pwfx` may be null on failed Open; fall back to 0.
        let fill = unsafe {
            if !wave.m_pwfx.is_null() && (*wave.m_pwfx).wBitsPerSample == 8 {
                128
            } else {
                0
            }
        };
        if self.m_bFillNextNotificationWithSilence == 0 {
            hr = wave.Read(
                locked.as_mut_ptr(),
                dwDSLockedBufferSize as DWORD,
                &mut dwBytesWrittenToBuffer,
            );
            if failed(hr) {
                crate::debug_print!(
                    "error : m_pWaveFile->Read in HandleWaveStreamNotification\n"
                );
                return dxtrace_err("Read", hr);
            }
        } else {
            locked.fill(fill);
            dwBytesWrittenToBuffer = dwDSLockedBufferSize as DWORD;
        }

        // If we read less than requested, the file is short.
        if (dwBytesWrittenToBuffer as usize) < dwDSLockedBufferSize {
            if bLoopedPlay == 0 {
                locked[dwBytesWrittenToBuffer as usize..dwDSLockedBufferSize].fill(fill);
                self.m_bFillNextNotificationWithSilence = TRUE;
            } else {
                let mut dwReadSoFar = dwBytesWrittenToBuffer as usize;
                while dwReadSoFar < dwDSLockedBufferSize {
                    hr = wave.ResetFile(true);
                    if failed(hr) {
                        crate::debug_print!(
                            "error : m_pWaveFile->ResetFile in HandleWaveStreamNotification\n"
                        );
                        return dxtrace_err("ResetFile", hr);
                    }
                    hr = wave.Read(
                        locked[dwReadSoFar..].as_mut_ptr(),
                        (dwDSLockedBufferSize - dwReadSoFar) as DWORD,
                        &mut dwBytesWrittenToBuffer,
                    );
                    if failed(hr) {
                        crate::debug_print!(
                            "error : m_pWaveFile->Read(+) in HandleWaveStreamNotification\n"
                        );
                        return dxtrace_err("Read", hr);
                    }
                    dwReadSoFar = dwReadSoFar.wrapping_add(dwBytesWrittenToBuffer as usize);
                    if dwBytesWrittenToBuffer == 0 {
                        break;
                    }
                }
            }
        }

        hr = buf.GetCurrentPosition(Some(&mut dwCurrentPlayPos), None);
        if failed(hr) {
            crate::debug_print!(
                "error : m_apDSBuffer[0]->GetCurrentPosition in HandleWaveStreamNotification\n"
            );
            return dxtrace_err("GetCurrentPosition", hr);
        }

        if dwCurrentPlayPos < self.m_dwLastPlayPos {
            dwPlayDelta = (self.base.m_dwDSBufferSize - self.m_dwLastPlayPos) + dwCurrentPlayPos;
        } else {
            dwPlayDelta = dwCurrentPlayPos - self.m_dwLastPlayPos;
        }

        self.m_dwPlayProgress = self.m_dwPlayProgress.wrapping_add(dwPlayDelta);
        self.m_dwLastPlayPos = dwCurrentPlayPos;

        if self.m_bFillNextNotificationWithSilence != 0 {
            // Don't cut the sound off before it's done playing.
            if self.m_dwPlayProgress >= wave.GetSize() {
                buf.Stop();
            }
        }

        self.m_dwNextWriteOffset += dwDSLockedBufferSize as DWORD;
        if self.base.m_dwDSBufferSize != 0 {
            self.m_dwNextWriteOffset %= self.base.m_dwDSBufferSize;
        }

        S_OK
    }

    pub fn Reset(&mut self) -> HRESULT {
        if self.base.m_pWaveFile.is_none() {
            return CO_E_NOTINITIALIZED;
        }

        self.m_dwLastPlayPos = 0;
        self.m_dwPlayProgress = 0;
        self.m_dwNextWriteOffset = 0;
        self.m_bFillNextNotificationWithSilence = FALSE;

        let mut bRestored: BOOL = FALSE;
        let mut hr = {
            let Some(buf) = self.base.GetBuffer(0) else {
                return CO_E_NOTINITIALIZED;
            };
            CSound::restore_buffer_ref(buf, Some(&mut bRestored))
        };
        if failed(hr) {
            return dxtrace_err("RestoreBuffer", hr);
        }

        if bRestored != 0 {
            hr = self.base.fill_buffer_slot(0, FALSE);
            if failed(hr) {
                return dxtrace_err("FillBufferWithSound", hr);
            }
        }

        if let Some(wave) = self.base.m_pWaveFile.as_deref_mut() {
            wave.ResetFile(false);
        }

        self.base
            .GetBuffer(0)
            .map_or(CO_E_NOTINITIALIZED, |b| b.SetCurrentPosition(0))
    }

    pub fn StartFadeOut(&mut self, seconds: f32) {
        self.base.m_dwIsFadingOut = TRUE;
        self.base.m_dwCurFadeoutProgress = (seconds * 60.0) as i32;
        self.base.m_dwTotalFadeout = self.base.m_dwCurFadeoutProgress;
    }
}

// ---------------------------------------------------------------------------
// class CWaveFile
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct CWaveFile {
    pub m_pwfx: LPWAVEFORMATEX,
    pub m_hmmio: Option<Box<MmioFile>>,
    pub m_ck: MMCKINFO,
    pub m_ckRiff: MMCKINFO,
    pub m_dwSize: DWORD,
    pub m_mmioinfoOut: MMIOINFO,
    pub m_dwFlags: DWORD,
    pub m_bIsReadingFromMemory: BOOL,
    pub m_pbData: *mut u8,
    pub m_pbDataCur: *mut u8,
    pub m_ulDataSize: ULONG,

    // Zun extensions
    pub m_loopStartPoint: i32,
    pub m_loopEndPoint: i32,
}

impl Default for CWaveFile {
    fn default() -> Self {
        Self::new()
    }
}

impl CWaveFile {
    #[must_use]
    pub fn new() -> Self {
        Self {
            m_pwfx: null_mut(),
            m_hmmio: None,
            // The C++ constructor leaves these uninitialised; zeroing them is
            // observable only for invalid files and avoids undefined reads.
            m_ck: MMCKINFO::default(),
            m_ckRiff: MMCKINFO::default(),
            m_dwSize: 0,
            m_mmioinfoOut: MMIOINFO::default(),
            m_dwFlags: 0,
            m_bIsReadingFromMemory: FALSE,
            m_pbData: null_mut(),
            m_pbDataCur: null_mut(),
            m_ulDataSize: 0,
            m_loopEndPoint: 0,
            m_loopStartPoint: 0,
        }
    }

    pub fn SetLoopPoints(&mut self, start: i32, end: i32) {
        self.m_loopStartPoint = start;
        self.m_loopEndPoint = end;
    }

    pub fn Open(&mut self, strFileName: LPTSTR, pwfx: LPWAVEFORMATEX, dwFlags: DWORD) -> HRESULT {
        let mut hr = S_OK;

        self.m_dwFlags = dwFlags;
        self.m_bIsReadingFromMemory = FALSE;

        if self.m_dwFlags == WAVEFILE_READ {
            if strFileName.is_null() {
                return E_INVALIDARG;
            }
            free_waveformatex(self.m_pwfx);
            self.m_pwfx = null_mut();

            let mut mmioInfo = MMIOINFO::default();
            self.m_hmmio = mmio_open(strFileName, Some(&mut mmioInfo), MMIO_ALLOCBUF | MMIO_READ);
            if self.m_hmmio.is_none() {
                match mmioInfo.wErrorRet {
                    MMIOERR_ACCESSDENIED => {
                        crate::debug_print!("The file is protected and cannot be opened. \n")
                    }
                    MMIOERR_INVALIDFILE => crate::debug_print!(
                        "Another failure condition occurred. This is the default error for an open-file failure. \n"
                    ),
                    MMIOERR_PATHNOTFOUND => {
                        crate::debug_print!("The directory specification is incorrect. \n")
                    }
                    MMIOERR_SHARINGVIOLATION => crate::debug_print!(
                        "The file is being used by another application and is unavailable. \n"
                    ),
                    MMIOERR_TOOMANYOPENFILES => crate::debug_print!("too Meny Open Files \n"),
                    _ => {}
                }
                crate::debug_print!("error : mmioOpen in CWaveFile::Open()\n");
                return E_FAIL;
            }

            hr = self.ReadMMIO();
            if failed(hr) {
                mmio_close(&mut self.m_hmmio, 0);
                crate::debug_print!("error : ReadOpen in CWaveFile::Open()\n");
                return E_FAIL;
            }

            hr = self.ResetFile(false);
            if failed(hr) {
                crate::debug_print!("error : ResetFile in CWaveFile::Open()\n");
                return E_FAIL;
            }

            // After the reset, the size of the wav file is m_ck.cksize.
            self.m_dwSize = self.m_ck.cksize;
        }

        let _ = pwfx; // unused by the original READ path
        hr
    }

    pub fn OpenFromMemory(
        &mut self,
        pbData: *mut u8,
        ulDataSize: ULONG,
        pwfx: LPWAVEFORMATEX,
        dwFlags: DWORD,
    ) -> HRESULT {
        self.m_pwfx = pwfx;
        self.m_ulDataSize = ulDataSize;
        self.m_pbData = pbData;
        self.m_pbDataCur = pbData;
        self.m_bIsReadingFromMemory = TRUE;

        if dwFlags != WAVEFILE_READ {
            return E_NOTIMPL;
        }

        S_OK
    }

    /// Support function for reading a multimedia I/O stream. `m_hmmio` must be
    /// valid before calling. `protected` in C++.
    pub fn ReadMMIO(&mut self) -> HRESULT {
        let mut ckIn = MMCKINFO::default();
        let pcmWaveFormat: PCMWAVEFORMAT;

        self.m_pwfx = null_mut();

        let Some(hmmio) = self.m_hmmio.as_deref_mut() else {
            return dxtrace_err("mmioDescend", E_FAIL);
        };

        if mmio_descend(hmmio, &mut self.m_ckRiff, None, 0) != 0 {
            return dxtrace_err("mmioDescend", E_FAIL);
        }

        // Check to make sure this is a valid wave file.
        if self.m_ckRiff.ckid != FOURCC_RIFF || self.m_ckRiff.fccType != FOURCC_WAVE {
            return dxtrace_err_no_msgbox("mmioFOURCC", E_FAIL);
        }

        // Search the input file for the 'fmt ' chunk.
        ckIn.ckid = mmio_fourcc(b'f', b'm', b't', b' ');
        if mmio_descend(hmmio, &mut ckIn, Some(&self.m_ckRiff), MMIO_FINDCHUNK) != 0 {
            return dxtrace_err("mmioDescend", E_FAIL);
        }

        // Expect the 'fmt' chunk to be at least as large as PCMWAVEFORMAT.
        if ckIn.cksize < std::mem::size_of::<PCMWAVEFORMAT>() as DWORD {
            return dxtrace_err("sizeof(PCMWAVEFORMAT)", E_FAIL);
        }

        // Read the 'fmt ' chunk into `pcmWaveFormat`.
        let mut raw = [0u8; std::mem::size_of::<PCMWAVEFORMAT>()];
        if mmio_read(hmmio, &mut raw) != raw.len() as LONG {
            return dxtrace_err("mmioRead", E_FAIL);
        }
        // SAFETY: `raw` is exactly sizeof(PCMWAVEFORMAT) bytes.
        pcmWaveFormat = match parse_pcm_wave_format(&raw) {
            Some(pcm) => pcm,
            None => return E_FAIL,
        };

        // Allocate WAVEFORMATEX, reading the extra byte count for non-PCM data.
        if pcmWaveFormat.wf.wFormatTag == WAVE_FORMAT_PCM {
            self.m_pwfx = alloc_waveformatex(&pcmWaveFormat, &[]);
            if self.m_pwfx.is_null() {
                return dxtrace_err("m_pwfx", E_FAIL);
            }
        } else {
            let mut cb_extra_bytes = [0u8; 2];
            if mmio_read(hmmio, &mut cb_extra_bytes) != 2 {
                return dxtrace_err("mmioRead", E_FAIL);
            }
            let cb = read_u16_le(&cb_extra_bytes, 0) as usize;
            let mut extra = vec![0u8; cb];
            if mmio_read(hmmio, &mut extra) != extra.len() as LONG {
                free_waveformatex(self.m_pwfx);
                self.m_pwfx = null_mut();
                return dxtrace_err("mmioRead", E_FAIL);
            }
            self.m_pwfx = alloc_waveformatex(&pcmWaveFormat, &extra);
            if self.m_pwfx.is_null() {
                return dxtrace_err("new", E_FAIL);
            }
        }

        // Ascend the input file out of the 'fmt ' chunk.
        if mmio_ascend(hmmio, &mut ckIn, 0) != 0 {
            free_waveformatex(self.m_pwfx);
            self.m_pwfx = null_mut();
            return dxtrace_err("mmioAscend", E_FAIL);
        }

        S_OK
    }

    #[must_use]
    pub fn GetSize(&self) -> DWORD {
        self.m_dwSize
    }

    pub fn ResetFile(&mut self, loop_: bool) -> HRESULT {
        if self.m_bIsReadingFromMemory != 0 {
            self.m_pbDataCur = self.m_pbData;
        } else {
            let Some(hmmio) = self.m_hmmio.as_deref_mut() else {
                crate::debug_print!("error : m_hmmio\t== NULL in CWaveFile::ResetFile\n");
                return CO_E_NOTINITIALIZED;
            };

            if self.m_dwFlags == WAVEFILE_READ {
                // Seek to the data, then search for the 'data' chunk.
                if mmio_seek(
                    hmmio,
                    self.m_ckRiff.dwDataOffset + std::mem::size_of::<FOURCC>() as LONG,
                    SEEK_SET,
                ) == -1
                {
                    crate::debug_print!("error : mmioSeek in CWaveFile::ResetFile\n");
                    return dxtrace_err("mmioSeek", E_FAIL);
                }

                self.m_ck.ckid = mmio_fourcc(b'd', b'a', b't', b'a');
                let res = mmio_descend(hmmio, &mut self.m_ck, Some(&self.m_ckRiff), MMIO_FINDCHUNK);
                if res != 0 {
                    crate::debug_print!("error : mmioDescend in CWaveFile::ResetFile\n");
                    return dxtrace_err("mmioDescend", E_FAIL);
                }

                if 0 < self.m_loopEndPoint {
                    self.m_ck.cksize = self.m_loopEndPoint as DWORD;
                }
                if loop_ && 0 < self.m_loopStartPoint {
                    let mut mmioinfoIn = MMIOINFO::default();
                    if mmio_get_info(hmmio, &mut mmioinfoIn, 0) != 0 {
                        crate::debug_print!("error : mmioGetInfo in CWaveFile::ResetFile\n");
                        return E_FAIL;
                    }
                    for _ in 0..self.m_loopStartPoint {
                        if mmioinfoIn.pchNext == mmioinfoIn.pchEndRead {
                            if mmio_advance(hmmio, &mut mmioinfoIn, 0) != 0 {
                                crate::debug_print!(
                                    "error : mmioAdvance in CWaveFile::ResetFile\n"
                                );
                                return E_FAIL;
                            }
                            if mmioinfoIn.pchNext == mmioinfoIn.pchEndRead {
                                crate::debug_print!("error : mmioinfoIn.pchNext == mmioinfoIn.pchEndRead in CWaveFile::ResetFile\n");
                                return E_FAIL;
                            }
                        }
                        // SAFETY: `pchNext` points into the buffered data and
                        // the loop is bounded by the loop-start offset.
                        unsafe { mmioinfoIn.pchNext = mmioinfoIn.pchNext.add(1) };
                    }
                    self.m_ck.cksize = self
                        .m_ck
                        .cksize
                        .wrapping_sub(self.m_loopStartPoint as DWORD);
                    if mmio_set_info(hmmio, &mmioinfoIn, 0) != 0 {
                        crate::debug_print!("error : mmioSetInfo in CWaveFile::ResetFile\n");
                        return E_FAIL;
                    }
                }
            }
        }

        S_OK
    }

    pub fn Read(
        &mut self,
        pBuffer: *mut u8,
        dwSizeToRead: DWORD,
        pdwSizeRead: *mut DWORD,
    ) -> HRESULT {
        // SAFETY: out parameter is either null or writable, as in the original.
        unsafe {
            if self.m_bIsReadingFromMemory != 0 {
                if self.m_pbDataCur.is_null() {
                    return CO_E_NOTINITIALIZED;
                }
                if !pdwSizeRead.is_null() {
                    *pdwSizeRead = 0;
                }

                let used = self.m_pbDataCur.offset_from(self.m_pbData);
                if used < 0 {
                    return CO_E_NOTINITIALIZED;
                }
                let available = (self.m_ulDataSize as isize - used).max(0) as usize;
                let mut n = dwSizeToRead as usize;
                if n > available {
                    n = available;
                }
                std::ptr::copy_nonoverlapping(self.m_pbDataCur, pBuffer, n);
                if !pdwSizeRead.is_null() {
                    *pdwSizeRead = n as DWORD;
                }
                // The original does not advance m_pbDataCur here; keep that
                // behaviour (ResetFile is the only thing that moves it).
                return S_OK;
            }

            let Some(hmmio) = self.m_hmmio.as_deref_mut() else {
                return CO_E_NOTINITIALIZED;
            };
            if pBuffer.is_null() || pdwSizeRead.is_null() {
                return E_INVALIDARG;
            }

            *pdwSizeRead = 0;

            let mut mmioinfoIn = MMIOINFO::default();
            if mmio_get_info(hmmio, &mut mmioinfoIn, 0) != 0 {
                crate::debug_print!("error :\t{}:{}\n", file!(), line!());
                return dxtrace_err("mmioGetInfo", E_FAIL);
            }

            let mut cbDataIn = dwSizeToRead;
            if cbDataIn > self.m_ck.cksize {
                cbDataIn = self.m_ck.cksize;
            }
            self.m_ck.cksize -= cbDataIn;

            for cT in 0..cbDataIn {
                if mmioinfoIn.pchNext == mmioinfoIn.pchEndRead {
                    if mmio_advance(hmmio, &mut mmioinfoIn, MMIO_READ) != 0 {
                        crate::debug_print!("error :\t{}:{}\n", file!(), line!());
                        return dxtrace_err("mmioAdvance", E_FAIL);
                    }
                    if mmioinfoIn.pchNext == mmioinfoIn.pchEndRead {
                        crate::debug_print!("error :\t{}:{}\n", file!(), line!());
                        return dxtrace_err("mmioinfoIn.pchNext", E_FAIL);
                    }
                }

                *pBuffer.add(cT as usize) = *mmioinfoIn.pchNext.cast::<u8>();
                mmioinfoIn.pchNext = mmioinfoIn.pchNext.add(1);
            }

            if mmio_set_info(hmmio, &mmioinfoIn, 0) != 0 {
                crate::debug_print!("error :\t{}:{}\n", file!(), line!());
                return dxtrace_err("mmioSetInfo", E_FAIL);
            }

            *pdwSizeRead = cbDataIn;
            S_OK
        }
    }

    pub fn Close(&mut self) -> HRESULT {
        if self.m_dwFlags == WAVEFILE_READ {
            mmio_close(&mut self.m_hmmio, 0);
        }
        S_OK
    }

    #[must_use]
    pub fn GetFormat(&self) -> LPWAVEFORMATEX {
        self.m_pwfx
    }
}

impl Drop for CWaveFile {
    fn drop(&mut self) {
        self.Close();
        if self.m_bIsReadingFromMemory == FALSE {
            free_waveformatex(self.m_pwfx);
            self.m_pwfx = null_mut();
        }
    }
}

// ---------------------------------------------------------------------------
// Tests for the WAV header parsing helpers
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn make_wave(fmt_tag: u16, extra: &[u8]) -> Vec<u8> {
        // 16-byte PCMWAVEFORMAT, then (for non-PCM) cbSize + extra bytes.
        let mut fmt = Vec::new();
        fmt.extend_from_slice(&fmt_tag.to_le_bytes());
        fmt.extend_from_slice(&2u16.to_le_bytes());
        fmt.extend_from_slice(&44_100u32.to_le_bytes());
        fmt.extend_from_slice(&176_400u32.to_le_bytes());
        fmt.extend_from_slice(&4u16.to_le_bytes());
        fmt.extend_from_slice(&16u16.to_le_bytes());
        if fmt_tag != WAVE_FORMAT_PCM {
            fmt.extend_from_slice(&(extra.len() as u16).to_le_bytes());
            fmt.extend_from_slice(extra);
        }

        let data_size: DWORD = 32;
        let fmt_size = fmt.len() as DWORD;
        let riff_size = 4 + (8 + fmt_size) + (8 + data_size);
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&riff_size.to_le_bytes());
        v.extend_from_slice(b"WAVE");
        v.extend_from_slice(b"fmt ");
        v.extend_from_slice(&fmt_size.to_le_bytes());
        v.extend_from_slice(&fmt);
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data_size.to_le_bytes());
        v.extend_from_slice(&vec![0x80u8; data_size as usize]);
        v
    }

    #[test]
    fn parse_pcm_wave_format_reads_every_field() {
        let wave = make_wave(WAVE_FORMAT_PCM, &[]);
        let chunk = &wave[20..36];
        let pcm = parse_pcm_wave_format(chunk).expect("16-byte fmt chunk");
        // Copy each field out of the packed struct: `assert_eq!` would take a
        // reference to a potentially unaligned field.
        assert!(pcm.wf.wFormatTag == WAVE_FORMAT_PCM);
        assert!(pcm.wf.nChannels == 2);
        assert!(pcm.wf.nSamplesPerSec == 44_100);
        assert!(pcm.wf.nAvgBytesPerSec == 176_400);
        assert!(pcm.wf.nBlockAlign == 4);
        assert!(pcm.wBitsPerSample == 16);
    }

    #[test]
    fn parse_pcm_wave_format_rejects_short_chunk() {
        assert!(parse_pcm_wave_format(&[0u8; 15]).is_none());
        assert!(parse_pcm_wave_format(&[]).is_none());
    }

    #[test]
    fn parse_wave_fmt_chunk_handles_extra_bytes() {
        let wave = make_wave(3, &[1, 2, 3, 4]);
        let parsed = parse_wave_fmt_chunk(&wave).expect("fmt chunk in RIFF/WAVE");
        assert!(parsed.pcm.wf.wFormatTag == 3);
        assert_eq!(parsed.extra, &[1, 2, 3, 4]);

        let pcm_wave = make_wave(WAVE_FORMAT_PCM, &[]);
        let parsed = parse_wave_fmt_chunk(&pcm_wave).expect("pcm fmt chunk");
        assert!(parsed.extra.is_empty());

        let bad = make_wave(WAVE_FORMAT_PCM, &[]);
        assert!(parse_wave_fmt_chunk(&bad[4..]).is_none());
    }

    #[test]
    fn read_mmio_parses_pcm_header() {
        let mut wave = CWaveFile::new();
        wave.m_dwFlags = WAVEFILE_READ;
        wave.m_hmmio = mmio_open_memory(make_wave(WAVE_FORMAT_PCM, &[]));
        assert_eq!(wave.ReadMMIO(), S_OK);
        // SAFETY: ReadMMIO allocated a WAVEFORMATEX with alloc_waveformatex.
        unsafe {
            let wfx = std::ptr::read_unaligned(wave.m_pwfx);
            assert!(wfx.wFormatTag == WAVE_FORMAT_PCM);
            assert!(wfx.nChannels == 2);
            assert!(wfx.nSamplesPerSec == 44_100);
            assert!(wfx.wBitsPerSample == 16);
            assert!(wfx.cbSize == 0);
        }
    }

    #[test]
    fn read_mmio_parses_non_pcm_extra_bytes() {
        let mut wave = CWaveFile::new();
        wave.m_dwFlags = WAVEFILE_READ;
        wave.m_hmmio = mmio_open_memory(make_wave(0x0055, &[0xAA, 0xBB]));
        assert_eq!(wave.ReadMMIO(), S_OK);
        // SAFETY: ReadMMIO allocated a WAVEFORMATEX with two extra bytes.
        unsafe {
            let wfx = std::ptr::read_unaligned(wave.m_pwfx);
            assert!(wfx.wFormatTag == 0x0055);
            assert!(wfx.cbSize == 2);
            let tail = (wave.m_pwfx as *const u8).add(std::mem::size_of::<WAVEFORMATEX>());
            assert_eq!(*tail, 0xAA);
            assert_eq!(*tail.add(1), 0xBB);
        }
    }

    #[test]
    fn reset_file_finds_data_chunk_and_reads_it() {
        let mut wave = CWaveFile::new();
        wave.m_dwFlags = WAVEFILE_READ;
        wave.m_hmmio = mmio_open_memory(make_wave(WAVE_FORMAT_PCM, &[]));
        assert_eq!(wave.ReadMMIO(), S_OK);
        assert_eq!(wave.ResetFile(false), S_OK);
        let mut out = [0u8; 32];
        let mut read = 0;
        assert_eq!(wave.Read(out.as_mut_ptr(), 32, &mut read), S_OK);
        assert_eq!(read, 32);
        assert!(out.iter().all(|b| *b == 0x80));
    }
}
