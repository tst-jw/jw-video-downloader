//! Son d'une vidéo, lu par Windows lui-même (Media Foundation) : aucun programme externe.
//! Sortie : 16 000 échantillons par seconde, mono, comme Whisper les attend.
use std::path::Path;
use std::sync::atomic::AtomicBool;
#[cfg(windows)]
use std::sync::atomic::Ordering;

pub const RATE: u32 = 16_000;

/// Ramène un flux (entrelacé, `channels` voies, `rate` Hz) à 16 kHz mono, au fil de la lecture :
/// une vidéo d'une heure en 48 kHz stéréo ferait sinon plus d'un gigaoctet en mémoire.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Resampler { channels: usize, step: f64, pos: f64, next: f64, sum: f32, count: u32, pub out: Vec<f32> }

#[cfg_attr(not(windows), allow(dead_code))]
impl Resampler {
    pub fn new(rate: u32, channels: u32) -> Self {
        let step = rate.max(1) as f64 / RATE as f64;
        Self { channels: channels.max(1) as usize, step, pos: 0.0, next: step, sum: 0.0, count: 0, out: Vec::new() }
    }

    /// Moyenne des échantillons de chaque intervalle de 1/16 000 s (filtre simple, suffisant pour la voix).
    pub fn push(&mut self, data: &[f32]) {
        for frame in data.chunks_exact(self.channels) {
            let mono = frame.iter().sum::<f32>() / self.channels as f32;
            self.sum += mono;
            self.count += 1;
            self.pos += 1.0;
            if self.pos >= self.next {
                self.out.push(self.sum / self.count as f32);
                self.sum = 0.0;
                self.count = 0;
                self.next += self.step;
            }
        }
    }
}

#[cfg(windows)]
pub fn read(path: &Path, cancel: &AtomicBool) -> Result<Vec<f32>, String> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    let first_audio = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(|e| format!("Media Foundation indisponible : {e}"))?;
        let result = (|| -> Result<Vec<f32>, String> {
            let url = HSTRING::from(path.as_os_str());
            let reader = MFCreateSourceReaderFromURL(PCWSTR(url.as_ptr()), None).map_err(|e| format!("Vidéo illisible : {e}"))?;
            let _ = reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false);
            reader.SetStreamSelection(first_audio, true).map_err(|_| "Pas de piste son dans cette vidéo".to_string())?;
            // Windows décode le son en nombres à virgule ; la conversion en 16 kHz mono est faite ici.
            let wanted = MFCreateMediaType().map_err(|e| e.to_string())?;
            wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).map_err(|e| e.to_string())?;
            wanted.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float).map_err(|e| e.to_string())?;
            reader.SetCurrentMediaType(first_audio, None, &wanted).map_err(|e| format!("Son impossible à décoder : {e}"))?;
            let actual = reader.GetCurrentMediaType(first_audio).map_err(|e| e.to_string())?;
            let rate = actual.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(48_000);
            let channels = actual.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(2);
            let mut r = Resampler::new(rate, channels);
            loop {
                if cancel.load(Ordering::Relaxed) { return Err("Arrêté".into()); }
                let (mut flags, mut sample) = (0u32, None);
                reader.ReadSample(first_audio, 0, None, Some(&mut flags), None, Some(&mut sample)).map_err(|e| format!("Lecture du son : {e}"))?;
                if let Some(sample) = sample {
                    let buffer = sample.ConvertToContiguousBuffer().map_err(|e| e.to_string())?;
                    let (mut ptr, mut len) = (std::ptr::null_mut::<u8>(), 0u32);
                    buffer.Lock(&mut ptr, None, Some(&mut len)).map_err(|e| e.to_string())?;
                    if !ptr.is_null() && len >= 4 {
                        let data = std::slice::from_raw_parts(ptr as *const f32, len as usize / 4);
                        r.push(data);
                    }
                    let _ = buffer.Unlock();
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 { break; }
            }
            Ok(r.out)
        })();
        let _ = MFShutdown();
        result
    }
}

#[cfg(not(windows))]
pub fn read(_: &Path, _: &AtomicBool) -> Result<Vec<f32>, String> {
    Err("Lecture du son possible seulement sous Windows".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn resample() {
        // 1 s de 48 kHz stéréo -> 16 000 échantillons mono.
        let mut r = super::Resampler::new(48_000, 2);
        let data: Vec<f32> = (0..96_000).map(|i| if i % 2 == 0 { 0.5 } else { -0.5 }).collect();
        for chunk in data.chunks(1000) { r.push(chunk); }
        assert_eq!(r.out.len(), 16_000);
        assert!(r.out.iter().all(|x| x.abs() < 1e-6));
        let mut r = super::Resampler::new(44_100, 1);
        r.push(&vec![1.0; 44_100]);
        assert!((r.out.len() as i64 - 16_000).abs() <= 1);
    }
}
