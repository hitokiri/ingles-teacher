//! Alineación forzada por CTC (Fase 2): tiempos por fonema y GOP.
//!
//! Recibe los posteriors (log-probabilidades por cuadro y etiqueta) que produce
//! el modelo ONNX de alineación (wav2vec2 MMS-FA, ver docs/FASE2.md) y la
//! secuencia de etiquetas esperada, y devuelve en qué cuadros se dijo cada
//! fonema más un GOP casero (Goodness of Pronunciation): lo bien que el
//! modelo sostiene el fonema esperado frente a la mejor alternativa.
//!
//! Es cálculo puro sobre matrices ya obtenidas: no depende del modelo, así
//! que se prueba con señales sintéticas deterministas (mismo espíritu que
//! `prosody/`). El grafo ONNX y su carga viven en el submódulo [`engine`].

pub mod engine;

/// Un carácter (o fonema) alineado: intervalo en milisegundos y calidad de
/// pronunciación.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct PhoneSpan {
    /// Etiqueta del fonema (índice en el inventario del modelo).
    pub label: usize,
    pub start_ms: u32,
    pub end_ms: u32,
    /// GOP en escala log: esperado menos mejor alternativa, promediado
    /// sobre los cuadros del fonema. Más alto = mejor pronunciado.
    pub gop: f32,
}

/// Segmenta `emissions` (cuadros × etiquetas, log-probs) contra `target`.
///
/// Viterbi sobre la expansión clásica de CTC `t1 φ t2 φ … tn` (con blanco
/// entre todos los fonemas, lo que permite repeticiones como en "buffer"):
/// desde cada estado solo se puede permanecer o avanzar uno, y el
/// backtrace da el estado por cuadro. Los cuadros de un mismo fonema son
/// contiguos por construcción; los tramos consecutivos de la misma etiqueta
/// se fusionan.
///
/// `blank` es el índice del blanco; `ms_per_frame` convierte cuadros a ms.
/// Si la versión mejor no usa ningún fonema objetivo, devuelve vacío.
///
/// Fusiona etiquetas repetidas consecutivas ("buffer" en un tramo): para
/// eso está pensado el uso por fonemas. La alineación carácter a carácter
/// (el motor ONNX) usa [`segment_chars`], que no fusiona.
///
/// De momento solo la usan sus pruebas: el consumidor por fonemas es el
/// paso 4 del plan (llevar la alineación a `score_pronunciation`).
#[allow(dead_code)]
pub fn segment(emissions: &[Vec<f32>], target: &[usize], blank: usize, ms_per_frame: f32) -> Vec<PhoneSpan> {
    segment_with(emissions, target, blank, ms_per_frame, true)
}

/// Variante carácter a carácter: cada carácter del objetivo produce su
/// propio tramo, sin fusionar repetidas ("ll" son dos tramos). La ruta CTC
/// garantiza que cada carácter ocupa al menos un cuadro, así que la
/// longitud coincide exactamente con la del objetivo.
pub fn segment_chars(emissions: &[Vec<f32>], target: &[usize], blank: usize, ms_per_frame: f32) -> Vec<PhoneSpan> {
    segment_with(emissions, target, blank, ms_per_frame, false)
}

fn segment_with(
    emissions: &[Vec<f32>],
    target: &[usize],
    blank: usize,
    ms_per_frame: f32,
    merge: bool,
) -> Vec<PhoneSpan> {
    if emissions.is_empty() || target.is_empty() {
        return Vec::new();
    }
    let frames = emissions.len();

    // Expansión: [t1, φ, t2, φ, …, tn, φ], con las posiciones pares = fonema.
    // El blanco final absorbe el silencio de la grabación: sin él, la ruta
    // solo podía terminar a mitad de la secuencia y "sacrificaba" los
    // últimos caracteres cuando la toma termina en silencio (el caso real
    // de "three" que solo mostraba la "t").
    let expanded: Vec<usize> = target.iter().flat_map(|t| [*t, blank]).collect();
    let states = expanded.len();

    const NEG_INF: f32 = f32::NEG_INFINITY;

    // dp[k] = mejor log-prob acumulada terminando el cuadro actual en el estado k
    let mut dp = vec![NEG_INF; states];
    // back[k] = estado desde el que se llegó (para reconstruir la ruta)
    let mut back = vec![0usize; frames * states];

    dp[0] = emissions[0][expanded[0]];
    for t in 1..frames {
        let mut next = vec![NEG_INF; states];
        for k in 0..states {
            // Permanecer en k, o avanzar desde k-1 (nunca saltar estados:
            // los fonemas no se pueden omitir en la alineación forzada)
            let stay = if dp[k] == NEG_INF { NEG_INF } else { dp[k] + emissions[t][expanded[k]] };
            let advance = if k > 0 && dp[k - 1] == NEG_INF {
                NEG_INF
            } else if k > 0 {
                dp[k - 1] + emissions[t][expanded[k]]
            } else {
                NEG_INF
            };
            if stay >= advance {
                next[k] = stay;
                back[t * states + k] = k;
            } else {
                next[k] = advance;
                back[t * states + k] = k - 1;
            }
        }
        dp = next;
    }

    // El backtrace arranca en el mejor de los DOS últimos estados: el
    // último fonema o el blanco final. Terminar antes (a mitad de la
    // secuencia) dejaría caracteres sin alinear; la alineación forzada
    // tiene que cubrir el texto completo.
    let mut best = states - 2;
    if dp[states - 1] > dp[best] {
        best = states - 1;
    }
    let mut path = vec![0usize; frames];
    let mut k = best;
    for t in (0..frames).rev() {
        path[t] = k;
        k = back[t * states + k];
    }

    // Comprimir la ruta en tramos contiguos por estado expandido (en cuadros)
    let mut chunks: Vec<(usize, usize, usize)> = Vec::new(); // (etiqueta, desde, hasta)
    let mut start = 0;
    for t in 1..=frames {
        if t == frames || path[t] != path[start] {
            let state = path[start];
            // Solo los estados pares son fonemas; los impares son blancos
            if state.is_multiple_of(2) {
                chunks.push((expanded[state], start, t));
            }
            start = t;
        }
    }

    // Fusionar fonemas repetidos consecutivos ("buffer": las dos efes son un tramo),
    // promediando el GOP con el peso de los cuadros de cada parte.
    let mut merged: Vec<(usize, usize, usize, f32)> = Vec::with_capacity(chunks.len());
    for (label, from, to) in chunks {
        let gop = gop_over(emissions, from, to, label);
        match merged.last_mut() {
            Some(last) if merge && last.0 == label => {
                let antes = (last.2 - last.1) as f32; // cuadros de la parte anterior
                let ahora = (to - from) as f32;
                let total = antes + ahora;
                last.2 = to;
                last.3 = (last.3 * antes + gop * ahora) / total;
            }
            _ => merged.push((label, from, to, gop)),
        }
    }

    merged
        .into_iter()
        .map(|(label, from, to, gop)| PhoneSpan {
            label,
            start_ms: (from as f32 * ms_per_frame).round() as u32,
            end_ms: (to as f32 * ms_per_frame).round() as u32,
            gop,
        })
        .collect()
}

/// GOP de un tramo: log-prob media del fonema esperado menos la log-prob
/// media del mejor rótulo que no lo sea (la "mejor alternativa").
fn gop_over(emissions: &[Vec<f32>], from: usize, to: usize, label: usize) -> f32 {
    let n = (to - from).max(1) as f32;
    let mut expected = 0.0f32;
    // Ojo: acumular desde -inf no acumula nada (-inf + x sigue siendo -inf);
    // se acumula desde 0 y se lleva la cuenta de si hubo alguna alternativa.
    let mut best_alt = 0.0f32;
    let mut any_alt = false;
    for row in &emissions[from..to] {
        expected += row[label];
        let mut alt = f32::NEG_INFINITY;
        for (i, &p) in row.iter().enumerate() {
            if i != label && p > alt {
                alt = p;
            }
        }
        if alt > f32::NEG_INFINITY {
            best_alt += alt;
            any_alt = true;
        }
    }
    if !any_alt {
        return 0.0;
    }
    expected / n - best_alt / n
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Emisiones sintéticas: en los cuadros dados, la etiqueta esperada
    /// domina (log-prob alta) y el resto queda muy abajo.
    fn synthetic(frames: &[(usize, usize)]) -> Vec<Vec<f32>> {
        // 6 etiquetas; 0 = blanco. La etiqueta 3 hace de "mejor alternativa"
        // (salvo cuando es la esperada) para que el GOP tenga señal.
        frames
            .iter()
            .map(|&(_, hot)| {
                let mut row = vec![-6.0f32; 6];
                row[hot] = -0.1;
                if hot != 3 {
                    row[3] = -2.5;
                }
                row
            })
            .collect()
    }

    #[test]
    fn alinea_cada_fonema_en_su_tramo() {
        // 4 cuadros del fonema 1, 2 del 2, 4 del 3 (blanco=0 en el resto).
        // La CTC exige al menos un blanco entre fonemas distintos: con 10
        // cuadros y 3 fonemas, 2 cuadros se van a blancos y los otros 8 se
        // reparten entre los fonemas (los cuadros de frontera pueden
        // absorberse en el blanco; lo robusto es lo estructural).
        let mut frames = Vec::new();
        for _ in 0..4 {
            frames.push((0, 1));
        }
        for _ in 0..2 {
            frames.push((0, 2));
        }
        for _ in 0..4 {
            frames.push((0, 3));
        }
        let emissions = synthetic(&frames);

        let spans = segment(&emissions, &[1, 2, 3], 0, 20.0);
        assert_eq!(spans.len(), 3);
        // Orden y etiquetas correctas, sin solaparse
        assert_eq!(spans.iter().map(|s| s.label).collect::<Vec<_>>(), vec![1, 2, 3]);
        for pair in spans.windows(2) {
            assert!(pair[0].end_ms <= pair[1].start_ms);
        }
        // El primer fonema arranca en el cuadro 0 y el último termina en el final
        assert_eq!(spans[0].start_ms, 0);
        assert_eq!(spans[2].end_ms, 200);
        // 8 de los 10 cuadros son de fonemas (2 blancos obligados) = 160 ms
        let total: u32 = spans.iter().map(|s| s.end_ms - s.start_ms).sum();
        assert_eq!(total, 160);
        // Ningún tramo queda vacío
        assert!(spans.iter().all(|s| s.end_ms > s.start_ms));
    }

    #[test]
    fn los_blancos_entre_fonemas_no_rompen_ni_cuentan() {
        // El modelo pone blanco en algunos cuadros intermedios: la ruta
        // los acepta (avanzar por φ) pero no producen tramos.
        let mut frames = Vec::new();
        for _ in 0..3 {
            frames.push((0, 1));
        }
        frames.push((0, 0)); // blanco dentro del tramo del fonema 1
        for _ in 0..3 {
            frames.push((0, 1));
        }
        let emissions = synthetic(&frames);

        let spans = segment(&emissions, &[1], 0, 20.0);
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].end_ms - spans[0].start_ms, 140);
    }

    #[test]
    fn fonemas_repetidos_se_fusionan_en_un_solo_tramo() {
        // "buffer": dos efes consecutivas con blanco entre medias
        let mut frames = Vec::new();
        for _ in 0..3 {
            frames.push((0, 2));
        }
        frames.push((0, 0));
        for _ in 0..3 {
            frames.push((0, 2));
        }
        let emissions = synthetic(&frames);

        let spans = segment(&emissions, &[2, 2], 0, 20.0);
        assert_eq!(spans.len(), 1);
        assert_eq!((spans[0].label, spans[0].start_ms, spans[0].end_ms), (2, 0, 140));
    }

    #[test]
    fn el_gop_castiga_cuando_el_mejor_alternativa_gana() {
        // Dos escenarios idénticos salvo en la fuerza del segundo mejor:
        // donde la alternativa compite, el GOP debe ser peor.
        let clean = synthetic(&[(0, 1); 4]);
        let noisy: Vec<Vec<f32>> = clean
            .iter()
            .map(|row| {
                let mut r = row.clone();
                r[3] = -0.2; // la alternativa casi empata con la esperada
                r
            })
            .collect();

        let gop_clean = segment(&clean, &[1], 0, 20.0)[0].gop;
        let gop_noisy = segment(&noisy, &[1], 0, 20.0)[0].gop;
        assert!(gop_clean > gop_noisy, "GOP limpio {gop_clean} debía superar al ruidoso {gop_noisy}");
        // Valores exactos del escenario: esperado -0.1; alternativa -2.5 (limpia) o -0.2 (ruidosa)
        assert!((gop_clean - 2.4).abs() < 1e-4, "GOP limpio {gop_clean} debía ser 2.4");
        assert!((gop_noisy - 0.1).abs() < 1e-4, "GOP ruidoso {gop_noisy} debía ser 0.1");
    }

    #[test]
    fn segment_chars_no_fusiona_repetidas() {
        // "buffer" carácter a carácter: las dos efes son dos tramos, no uno
        let mut frames = Vec::new();
        for _ in 0..3 {
            frames.push((0, 2));
        }
        frames.push((0, 0)); // el blanco que separa los dos tramos
        for _ in 0..3 {
            frames.push((0, 2));
        }
        let emissions = synthetic(&frames);

        let spans = segment_chars(&emissions, &[2, 2], 0, 20.0);
        assert_eq!(spans.len(), 2);
        assert!(spans.iter().all(|s| s.label == 2));
        assert!(spans[0].end_ms <= spans[1].start_ms);
        // Cada tramo conserva su GOP propio
        assert!(spans.iter().all(|s| s.gop.is_finite()));
    }

    /// Regresión con la voz real del usuario: "three" puntuaba 100 pero la
    /// alineación solo mostraba la «t» y avisaba que faltaba el resto. Con
    /// silencio al final, la ruta del Viterbi podía terminar a mitad de la
    /// secuencia; ahora la alineación forzada cubre todo el texto.
    #[test]
    fn el_silencio_final_no_sacrifica_los_ultimos_caracteres() {
        let mut frames = Vec::new();
        for _ in 0..3 {
            frames.push((0, 1)); // la «t» dicha
        }
        for _ in 0..6 {
            frames.push((0, 0)); // silencio de cola
        }
        let emissions = synthetic(&frames);

        let spans = segment_chars(&emissions, &[1, 2], 0, 20.0);
        assert_eq!(spans.len(), 2, "ambos caracteres deben quedar alineados: {spans:?}");
        assert_eq!(spans.iter().map(|s| s.label).collect::<Vec<_>>(), vec![1, 2]);
        // Ningún tramo vacío y en orden; el blanco final absorbe el
        // silencio de cola en vez de sacrificar el último carácter
        assert!(spans.iter().all(|s| s.end_ms > s.start_ms));
        assert!(spans[0].end_ms <= spans[1].start_ms);
    }

    #[test]
    fn sin_emisiones_o_sin_objetivo_no_hay_nada_que_alinear() {
        assert!(segment(&[], &[1], 0, 20.0).is_empty());
        let emissions = synthetic(&[(0, 1); 2]);
        assert!(segment(&emissions, &[], 0, 20.0).is_empty());
    }
}