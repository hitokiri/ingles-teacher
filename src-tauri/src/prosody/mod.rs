//! Prosodia: entonacion y ritmo de la grabacion, sin modelos nuevos.
//!
//! Fase 2 del plan (docs/PLAN.md §6 y docs/FASE2.md): la alineacion forzada
//! fonema a fonema exige un modelo de reconocimiento (decidida alli), pero la
//! **entonacion** y el **ritmo** se pueden medir con DSP puro sobre el PCM
//! que ya tenemos en memoria:
//!
//! - tono fundamental (F0) por autocorrelacion normalizada por cuadro;
//! - forma del contorno (sube / baja / plano) por minima regresion lineal;
//! - proporcion de voz y ritmo (palabras por minuto de voz).
//!
//! Todo ocurre en memoria y offline, como pide docs/SEGURIDAD.md.

use serde::Serialize;

/// Cuadro de 50 ms con salto de 10 ms: resolucion suficiente para F0
/// (70-400 Hz) y contornos de palabra o frase.
const FRAME: usize = 800;
const HOP: usize = 160;

/// Rango plausible de voz humana (Hz); los lags de autocorrelacion se derivan de el.
const F0_MIN: f64 = 70.0;
const F0_MAX: f64 = 400.0;

/// Periodicidad minima (autocorrelacion normalizada) para dar un cuadro por voiced.
const PERIODICITY_MIN: f64 = 0.5;

/// Energia rms minima para considerar que hay senal (corta el silencio).
const ENERGY_MIN: f64 = 0.01;

/// Inclinacion minima (Hz/s) para llamar "subiendo" o "bajando" a un contorno.
const SLOPE_MIN: f64 = 10.0;

/// Cuadros minimos con voz para juzgar la entonacion.
const VOICED_FRAMES_MIN: usize = 15;

/// Forma del contorno de entonacion de la grabacion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Contour {
    /// La voz baja al final: entonacion de afirmacion en ingles.
    Falling,
    /// La voz sube al final: suena a pregunta.
    Rising,
    /// El tono se mantiene sin inclinacion clara.
    Flat,
    /// No hubo voz suficiente para juzgar.
    NoVoice,
}

/// Informe de prosodia de una grabacion.
#[derive(Debug, Clone, Serialize)]
pub struct ProsodyReport {
    /// Fraccion de cuadros con voz (0..1)
    pub voiced_fraction: f64,
    /// Tono fundamental medio en Hz, si hubo voz
    pub mean_f0: Option<f64>,
    /// Desviacion tipica del F0 en Hz
    pub f0_std: Option<f64>,
    /// Rango p10..p90 del F0 en Hz
    pub f0_range: Option<[f64; 2]>,
    /// Contorno muestreado como [tiempo en s, F0 en Hz] para la grafica
    pub contour: Vec<[f64; 2]>,
    /// Forma del contorno
    pub contour_shape: Contour,
    /// Palabras por minuto de voz, si se paso el conteo de palabras
    pub words_per_minute: Option<f64>,
    /// Comentarios en claro para quien practica (maximo 3)
    pub notes: Vec<String>,
}

/// Un cuadro de audio: tiempo inicial en segundos, energia rms e indice
/// inicial en la muestra (la ventana se recorta bajo demanda).
struct Frame {
    t: f64,
    energy: f64,
    start: usize,
}

/// Analiza el PCM mono (ya a su sample rate) de la ultima grabacion.
/// `words` es el numero de palabras reconocidas, para el ritmo; opcional.
pub fn analyze(samples: &[f32], sample_rate: u32, words: Option<usize>) -> ProsodyReport {
    let frames = collect_frames(samples, sample_rate);
    let voiced = voiced_f0(samples, &frames, sample_rate);

    let total = frames.len().max(1);
    let voiced_fraction = voiced.len() as f64 / total as f64;

    let mut notes = Vec::new();

    if voiced.len() < VOICED_FRAMES_MIN {
        notes.push("Casi no se detecto voz en la grabacion.".to_string());
        return ProsodyReport {
            voiced_fraction,
            mean_f0: None,
            f0_std: None,
            f0_range: None,
            contour: Vec::new(),
            contour_shape: Contour::NoVoice,
            words_per_minute: None,
            notes,
        };
    }

    let f0s: Vec<f64> = voiced.iter().map(|(_, f0)| *f0).collect();
    let mean = f0s.iter().sum::<f64>() / f0s.len() as f64;
    let variance = f0s.iter().map(|f| (f - mean) * (f - mean)).sum::<f64>() / f0s.len() as f64;
    let std = variance.sqrt();

    let mut sorted = f0s.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let p10 = sorted[(sorted.len() as f64 * 0.10) as usize];
    let p90 = sorted[((sorted.len() as f64 * 0.90) as usize).min(sorted.len() - 1)];

    let shape = contour_shape(&voiced);

    let mut words_per_minute = None;
    if let Some(count) = words {
        let voiced_seconds = voiced.len() as f64 * (HOP as f64) / (sample_rate as f64);
        if voiced_seconds > 0.1 && count > 0 {
            words_per_minute = Some(count as f64 / voiced_seconds * 60.0);
        }
    }

    match shape {
        Contour::Falling => notes.push("La voz baja al final: asi se dicen las afirmaciones en ingles.".to_string()),
        Contour::Rising => notes.push("La voz sube al final: suena a pregunta.".to_string()),
        Contour::Flat => notes.push("El tono se mantiene plano; en ingles una afirmacion suele bajar al final.".to_string()),
        Contour::NoVoice => {}
    }
    if let Some(rate) = words_per_minute {
        notes.push(format!("Ritmo: {rate:.0} palabras por minuto de voz."));
    }
    notes.truncate(3);

    ProsodyReport {
        voiced_fraction,
        mean_f0: Some(mean),
        f0_std: Some(std),
        f0_range: Some([p10, p90]),
        contour: downsample(&voiced, 100),
        contour_shape: shape,
        words_per_minute,
        notes,
    }
}

/// Ventanas solapadas con su tiempo e energia rms.
fn collect_frames(samples: &[f32], sample_rate: u32) -> Vec<Frame> {
    let mut frames = Vec::new();
    let mut start = 0;
    while start + FRAME <= samples.len() {
        let window = &samples[start..start + FRAME];
        let energy = (window.iter().map(|s| (*s) as f64 * (*s) as f64).sum::<f64>() / FRAME as f64).sqrt();
        frames.push(Frame {
            t: start as f64 / sample_rate as f64,
            energy,
            start,
        });
        start += HOP;
    }
    frames
}

/// Cuadros con voz: (tiempo en s, F0 en Hz).
///
/// Voz = energia absoluta minima (corta el silencio) Y periodicidad
/// suficiente en la autocorrelacion (corta ruido y fricativas).
fn voiced_f0(samples: &[f32], frames: &[Frame], sample_rate: u32) -> Vec<(f64, f64)> {
    let lag_min = (sample_rate as f64 / F0_MAX) as usize;
    let lag_max = (sample_rate as f64 / F0_MIN) as usize;
    let mut out = Vec::new();

    for frame in frames {
        if frame.energy < ENERGY_MIN {
            continue;
        }
        if let Some(f0) = estimate_f0(&samples[frame.start..frame.start + FRAME], sample_rate, lag_min, lag_max) {
            out.push((frame.t, f0));
        }
    }
    out
}

/// F0 por autocorrelacion normalizada con interpolacion parabolica del pico.
fn estimate_f0(window: &[f32], sample_rate: u32, lag_min: usize, lag_max: usize) -> Option<f64> {
    // Quitar la componente continua: un offset de DC (comun en microfonos y
    // sensores) correlaciona "perfecto" en todo lag y disfrazaria ruido de voz
    let mu: f64 = window.iter().map(|s| *s as f64).sum::<f64>() / window.len() as f64;
    let x: Vec<f64> = window.iter().map(|s| *s as f64 - mu).collect();
    let r0: f64 = x.iter().map(|v| v * v).sum();
    if r0 <= 0.0 {
        return None;
    }

    let mut best_lag = 0usize;
    let mut best = 0.0f64;
    let mut norms = vec![0.0f64; lag_max + 1];

    for lag in lag_min..=lag_max {
        let n = x.len() - lag;
        let sum: f64 = x[..n].iter().zip(&x[lag..]).map(|(a, b)| a * b).sum();
        let norm = sum / r0;
        norms[lag] = norm;
        if norm > best {
            best = norm;
            best_lag = lag;
        }
    }

    if best < PERIODICITY_MIN {
        return None;
    }

    // Interpolacion parabolica alrededor del pico para resolver mejor que
    // un entero de lag (a 16 kHz, un lag son ~1-6 Hz segun la zona)
    let a = norms[best_lag.saturating_sub(1).max(lag_min)];
    let b = norms[best_lag];
    let c = norms[(best_lag + 1).min(lag_max)];
    let denom = a - 2.0 * b + c;
    let shift = if denom.abs() > 1e-12 { 0.5 * (a - c) / denom } else { 0.0 };
    let lag = (best_lag as f64 + shift.clamp(-1.0, 1.0)).max(1.0);

    Some(sample_rate as f64 / lag)
}

/// Inclinacion del contorno por minima regresion lineal sobre (t, F0).
fn contour_shape(voiced: &[(f64, f64)]) -> Contour {
    let n = voiced.len() as f64;
    if voiced.len() < VOICED_FRAMES_MIN {
        return Contour::NoVoice;
    }
    let sum_t: f64 = voiced.iter().map(|(t, _)| t).sum();
    let sum_f: f64 = voiced.iter().map(|(_, f)| *f).sum();
    let sum_tf: f64 = voiced.iter().map(|(t, f)| t * f).sum();
    let sum_tt: f64 = voiced.iter().map(|(t, _)| t * t).sum();
    let denom = n * sum_tt - sum_t * sum_t;
    if denom.abs() < 1e-9 {
        return Contour::Flat;
    }
    let slope = (n * sum_tf - sum_t * sum_f) / denom; // Hz por segundo
    if slope > SLOPE_MIN {
        Contour::Rising
    } else if slope < -SLOPE_MIN {
        Contour::Falling
    } else {
        Contour::Flat
    }
}

/// Muestra el contorno con como maximo `max` puntos para la grafica.
fn downsample(voiced: &[(f64, f64)], max: usize) -> Vec<[f64; 2]> {
    let step = ((voiced.len() + max - 1) / max).max(1);
    voiced.iter().step_by(step).map(|(t, f)| [*t, *f]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 16_000;

    /// Senoide pura a `freq` Hz con envolvente de inicio/final corta.
    fn tone(seconds: f64, from: f64, to: f64) -> Vec<f32> {
        let n = (seconds * SR as f64) as usize;
        let mut phase = 0.0f64;
        (0..n)
            .map(|i| {
                let t = i as f64 / SR as f64;
                let frac = t / seconds;
                let freq = from + (to - from) * frac;
                phase += 2.0 * std::f64::consts::PI * freq / SR as f64;
                // Envolvente de 20 ms para no tener discontinuidades bruscas
                let edge = (t / 0.02).min((seconds - t) / 0.02).clamp(0.0, 1.0);
                (0.3 * phase.sin() * edge) as f32
            })
            .collect()
    }

    /// Ruido blanco determinista (LCG), sin periodicidad ni offset de DC.
    fn noise(seconds: f64) -> Vec<f32> {
        let n = (seconds * SR as f64) as usize;
        let mut state = 42u64;
        (0..n)
            .map(|_| {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                // Bits altos del LCG en [-1, 1)
                ((state >> 33) as f32 / 1_073_741_824.0 - 1.0) * 0.2
            })
            .collect()
    }

    #[test]
    fn un_offset_de_dc_no_confunde_al_tono() {
        // Regression: sin quitar la media, el DC correlaciona "perfecto" en
        // todo lag y cualquier senal (hasta ruido) parece voz con F0 falso
        let con_dc: Vec<f32> = tone(1.0, 200.0, 200.0).iter().map(|s| s + 50.0).collect();
        let report = analyze(&con_dc, SR, None);
        let mean = report.mean_f0.expect("con tono debe haber F0");
        assert!((mean - 200.0).abs() < 3.0, "F0 medio {mean} lejos de 200 con DC");
        assert_eq!(report.contour_shape, Contour::Flat);
    }

    #[test]
    fn un_tono_estable_se_mide_bien() {
        let report = analyze(&tone(1.0, 200.0, 200.0), SR, None);
        assert!(report.voiced_fraction > 0.9, "casi todo deberia ser voz");
        let mean = report.mean_f0.expect("con tono debe haber F0");
        assert!((mean - 200.0).abs() < 3.0, "F0 medio {mean} lejos de 200");
        assert_eq!(report.contour_shape, Contour::Flat);
    }

    #[test]
    fn un_barrido_subente_se_reconoce_como_subiendo() {
        let report = analyze(&tone(1.0, 150.0, 300.0), SR, None);
        assert_eq!(report.contour_shape, Contour::Rising);
        let range = report.f0_range.expect("rango");
        assert!(range[0] < 180.0 && range[1] > 270.0, "rango {range:?}");
    }

    #[test]
    fn un_barrido_bajante_se_reconoce_como_bajando() {
        let report = analyze(&tone(1.0, 300.0, 150.0), SR, None);
        assert_eq!(report.contour_shape, Contour::Falling);
    }

    #[test]
    fn el_silencio_no_tiene_voz() {
        let report = analyze(&vec![0.0f32; SR as usize], SR, None);
        assert_eq!(report.voiced_fraction, 0.0);
        assert_eq!(report.contour_shape, Contour::NoVoice);
        assert!(report.mean_f0.is_none());
        assert!(report.contour.is_empty());
        assert!(!report.notes.is_empty());
    }

    #[test]
    fn el_ruido_no_pasa_como_voz() {
        let report = analyze(&noise(1.0), SR, None);
        assert!(
            report.voiced_fraction < 0.25,
            "el ruido no deberia sonar como voz: {}",
            report.voiced_fraction
        );
    }

    #[test]
    fn el_ritmo_sale_de_las_palabras_y_el_tiempo_de_voz() {
        // 2 palabras en ~1 s de voz = 120 palabras por minuto
        let report = analyze(&tone(1.0, 180.0, 180.0), SR, Some(2));
        let rate = report.words_per_minute.expect("con palabras debe haber ritmo");
        assert!((rate - 120.0).abs() < 15.0, "ritmo {rate} lejos de 120");
    }

    #[test]
    fn el_contorno_queda_muestreado_para_la_grafica() {
        let report = analyze(&tone(3.0, 200.0, 200.0), SR, None);
        assert!(!report.contour.is_empty());
        assert!(report.contour.len() <= 100);
        // El contorno va ordenado por tiempo
        for pair in report.contour.windows(2) {
            assert!(pair[0][0] <= pair[1][0]);
        }
    }
}