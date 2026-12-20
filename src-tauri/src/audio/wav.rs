//! Codificación WAV (PCM 16 bits) para reproducir en la interfaz lo que ya
//! está en memoria. Se usa para que quien practica escuche su propia toma y
//! la compare con la pronunciación modelo.
//!
//! Privacidad: los bytes viajan al webview por IPC y se reproducen desde un
//! Blob en memoria; nunca se escriben a disco (docs/SEGURIDAD.md).

/// Convierte PCM mono f32 (-1..1) a un WAV PCM de 16 bits listo para enviar.
pub fn to_wav(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_bytes = samples.len() as u32 * 2;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);

    // Cabecera RIFF/WAVE de 44 bytes (PCM lineal, mono)
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // tamaño del fmt (PCM)
    wav.extend_from_slice(&1u16.to_le_bytes()); // audioFormat: PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // canales: mono
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits por muestra
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());

    // f32 -> s16 con saturación (valores fuera de rango no desbordan)
    for s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let value = (clamped * 32767.0).round() as i16;
        wav.extend_from_slice(&value.to_le_bytes());
    }

    wav
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_wav_lleva_cabecera_y_muestra_de_mas() {
        let samples = [0.0f32, 0.5, -0.5, 1.0];
        let wav = to_wav(&samples, 16_000);
        // 44 de cabecera + 4 muestras x 2 bytes
        assert_eq!(wav.len(), 44 + 8);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        // El tamaño de datos de la cabecera coincide con el cuerpo real
        let declared = u32::from_le_bytes(wav[40..44].try_into().unwrap());
        assert_eq!(declared as usize, wav.len() - 44);
    }

    #[test]
    fn el_wav_satura_los_extremos() {
        let wav = to_wav(&[1.5f32, -1.5], 16_000);
        // 1.5 se satura a 1.0 -> 32767; -1.5 a -1.0 -> -32767
        let first = i16::from_le_bytes(wav[44..46].try_into().unwrap());
        let second = i16::from_le_bytes(wav[46..48].try_into().unwrap());
        assert_eq!(first, 32767);
        assert_eq!(second, -32767);
    }

    #[test]
    fn un_wav_vacio_tambien_lleva_cabecera() {
        let wav = to_wav(&[], 16_000);
        assert_eq!(wav.len(), 44);
    }
}