//! Motor ONNX de la alineación forzada (Fase 2).
//!
//! Carga el grafo exportado (wav2vec2 MMS-FA, ver docs/FASE2.md) desde el
//! directorio de modelos de la app, corre la forma de onda de la grabación
//! y convierte los posteriors en `PhoneSpan` por carácter con `segment`.
//!
//! El modelo NO se descarga solo: los pesos de Meta son CC-BY-NC 4.0, así
//! que quien use la app los coloca a mano (`mms-fa.onnx` +
//! `mms-fa-labels.json` en el directorio de modelos). Si no están, los
//! comandos lo explican con claridad en vez de fallar en silencio.

use std::path::Path;
use std::sync::Mutex;

use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::Tensor;
use serde::Serialize;

use super::{segment_chars, PhoneSpan};

/// Nombres de archivo que se esperan en el directorio de modelos.
pub const MODEL_FILE: &str = "mms-fa.onnx";
pub const LABELS_FILE: &str = "mms-fa-labels.json";

/// wav2vec2 MMS-FA: stride 320 a 16 kHz → 20 ms por cuadro.
const MS_PER_FRAME: f32 = 20.0;

/// Resultado de alinear un texto contra una grabación. El modelo MMS-FA
/// alinea a nivel de carácter (inventario uroman), no de fonema CMU.
#[derive(Debug, Clone, Serialize)]
pub struct Alignment {
    /// Caracteres del texto que se intentaron alinear, en orden.
    pub chars: Vec<String>,
    /// Un tramo por carácter, en el mismo orden: la alineación forzada
    /// cubre todo el texto (el blanco final absorbe el silencio de cola).
    pub spans: Vec<PhoneSpan>,
}

/// El grafo cargado y su inventario de etiquetas.
///
/// `Session` de ort es `Send` pero pide `&mut` para correr: mutabilidad
/// interior para poder compartirla entre hilos sin bloquear la carga.
pub struct Aligner {
    session: Mutex<Session>,
    labels: Vec<String>,
    blank: usize,
}

impl Aligner {
    /// Carga el grafo y el inventario de etiquetas del directorio.
    pub fn load(dir: &Path) -> Result<Self, String> {
        let model = dir.join(MODEL_FILE);
        let labels_path = dir.join(LABELS_FILE);

        // Sin el modelo no hay milagro: mensaje claro de dónde ponerlo
        // (los pesos son CC-BY-NC 4.0, la app no los descarga sola)
        if !model.is_file() || !labels_path.is_file() {
            return Err(format!(
                "El modelo de alineación no está instalado: copia {MODEL_FILE} y {LABELS_FILE} en {}",
                dir.display()
            ));
        }

        let raw = std::fs::read_to_string(&labels_path)
            .map_err(|e| format!("No se pudieron leer las etiquetas ({labels_path:?}): {e}"))?;
        let labels: Vec<String> =
            serde_json::from_str(&raw).map_err(|e| format!("Las etiquetas están inválidas: {e}"))?;

        let blank = labels
            .iter()
            .position(|label| label == "-")
            .ok_or("El inventario de etiquetas no trae el blanco '-'")?;
        if labels.last().map(String::as_str) != Some("*") {
            return Err("El inventario no termina en la estrella '*': ¿export viejo?".to_string());
        }

        log::info!("Cargando el modelo de alineación forzada");
        // El entorno es obligatorio para crear sesiones; la sesión guarda su
        // propia referencia interna, así que aquí puede vivir solo un instante
        let env = ort::init()
            .build()
            .map_err(|e| format!("No se pudo preparar onnxruntime: {e}"))?;
        let session = Session::builder(&env)
            .map_err(|e| format!("No se pudo preparar onnxruntime: {e}"))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| format!("No se pudo optimizar el grafo: {e}"))?
            .with_intra_threads(threads())
            .map_err(|e| format!("No se pudieron fijar los hilos: {e}"))?
            .commit_from_file(&model)
            .map_err(|e| format!("No se pudo cargar el modelo de alineación: {e}"))?;

        Ok(Self {
            session: Mutex::new(session),
            labels,
            blank,
        })
    }

    /// Si el modelo está en el directorio (lo consulta la interfaz para
    /// mostrar el aviso de instalación en vez de un error raro).
    pub fn is_available(dir: &Path) -> bool {
        dir.join(MODEL_FILE).is_file() && dir.join(LABELS_FILE).is_file()
    }

    /// Corre el grafo sobre el PCM (mono 16 kHz) y alinea `text`.
    pub fn align(&self, samples: &[f32], text: &str) -> Result<Alignment, String> {
        if samples.is_empty() {
            return Err("No hay audio para alinear".to_string());
        }
        let target = map_text(&self.labels, text);
        if target.is_empty() {
            return Err("El texto no tiene letras que el modelo pueda alinear".to_string());
        }

        let mut session = self
            .session
            .lock()
            .map_err(|_| "El alineador está ocupado".to_string())?;

        // El silencio al final de la grabación hunde los posteriors del
        // último carácter: la ruta Viterbi terminaría antes de llegar. Se
        // recorta el silencio y los tiempos se vuelven al eje original.
        let (trimmed, offset) = trim_silence(samples);
        let emissions = run_graph(&mut session, &trimmed)?;

        // Carácter a carácter: un tramo por letra, sin fusionar repetidas
        let offset_ms = (offset as f32 / 16.0).round() as u32; // 16 muestras = 1 ms
        let spans = segment_chars(&emissions, &target, self.blank, MS_PER_FRAME)
            .into_iter()
            .map(|span| PhoneSpan {
                start_ms: span.start_ms + offset_ms,
                end_ms: span.end_ms + offset_ms,
                ..span
            })
            .collect();
        Ok(Alignment {
            chars: target.iter().map(|&index| self.labels[index].clone()).collect(),
            spans,
        })
    }
}

/// Corre el grafo sobre una forma de onda y devuelve los posteriors
/// (cuadros × etiquetas) listos para segmentar.
fn run_graph(session: &mut Session, samples: &[f32]) -> Result<Vec<Vec<f32>>, String> {
    let shape = vec![1i64, samples.len() as i64];
    let input = Tensor::from_array((shape, samples.to_vec()))
        .map_err(|e| format!("No se pudo preparar el audio: {e}"))?;

    let outputs = session
        .run(ort::inputs![input])
        .map_err(|e| format!("La inferencia de alineación falló: {e}"))?;

    let (dims, data) = outputs[0]
        .try_extract_tensor::<f32>()
        .map_err(|e| format!("La salida del grafo no son números: {e}"))?;
    if dims.len() != 3 || dims[0] != 1 {
        return Err(format!("Se esperaba una salida (1, cuadros, vocab), llegó {dims:?}"));
    }
    let vocab = dims[2] as usize;
    // (1, cuadros, vocab) en orden por filas: cada cuadro es una fila
    Ok(data.chunks(vocab).map(<[f32]>::to_vec).collect())
}

/// Recorta el silencio inicial y final: cuadros de 10 ms cuyo RMS supere
/// el umbral. Devuelve el audio recortado y el desplazamiento (en muestras)
/// para volver al eje de la grabación original. Si todo es silencio, no
/// recorta nada.
fn trim_silence(samples: &[f32]) -> (Vec<f32>, usize) {
    const FRAME: usize = 160; // 10 ms a 16 kHz
    if samples.len() < FRAME * 3 {
        return (samples.to_vec(), 0);
    }

    let mut peak = 0.0f32;
    let mut rms = Vec::new();
    for chunk in samples.chunks(FRAME) {
        let mean_sq = chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32;
        let r = mean_sq.sqrt();
        peak = peak.max(r);
        rms.push(r);
    }
    // Umbral con piso absoluto (para no dispararse con audio bajísimo) y
    // relativo al pico: bajo a propósito, las consonantes finales son
    // débiles y recortarlas de más dejaría la cola sin alinear
    let threshold = peak.max(0.02) * 0.08;

    let first = rms.iter().position(|&r| r > threshold).unwrap_or(0);
    let last = rms.iter().rposition(|&r| r > threshold).unwrap_or(rms.len() - 1);
    if first == 0 && last == rms.len() - 1 {
        return (samples.to_vec(), 0);
    }

    // Margen de 2 cuadros de 10 ms: los silencios de cola hunden los
    // posteriors del último sonido y la ruta Viterbi terminaría antes
    const MARGIN: usize = 2;
    let from = first.saturating_sub(MARGIN);
    let to = (last + MARGIN + 1).min(rms.len());
    // El último cuadro puede venir incompleto (la grabación rara vez es
    // múltiplo de FRAME): la rebanada termina en el final real del audio
    let end = (to * FRAME).min(samples.len());
    (samples[from * FRAME..end].to_vec(), from * FRAME)
}

/// Mapea el texto a índices del inventario: minúsculas, se queda solo con
/// caracteres que existan en el inventario (letras y apóstrofo) y descarta
/// espacios y puntuación — los huecos los cubre el blanco en la CTC.
pub fn map_text(labels: &[String], text: &str) -> Vec<usize> {
    text.to_lowercase()
        .chars()
        .filter_map(|c| {
            let letter = c.to_string();
            labels.iter().position(|label| label == &letter)
        })
        .filter(|&index| labels[index] != "-" && labels[index] != "*")
        .collect()
}

/// Hilos para la inferencia: ni todos (satura) ni uno (va lento), igual
/// que en el motor de reconocimiento.
fn threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn etiquetas() -> Vec<String> {
        vec!["-".to_string(), "a".into(), "b".into(), "*".into()]
    }

    #[test]
    fn map_text_se_queda_solo_con_lo_alineable() {
        let labels = etiquetas();
        // Minúsculas, letras del inventario; fuera espacios, puntuación,
        // dígitos y letras que no existan en el inventario (a=1, b=2, z fuera)
        assert_eq!(map_text(&labels, "A b! 3 z"), vec![1, 2]);
        // El blanco y la estrella nunca salen de un texto
        assert!(map_text(&labels, "-*").is_empty());
        // Texto sin nada alineable queda vacío (el comando avisa)
        assert!(map_text(&labels, "¡¿?,").is_empty());
    }

    #[test]
    fn sin_archivos_no_hay_modelo() {
        assert!(!Aligner::is_available(Path::new("/no/existe")));
    }

    #[test]
    fn trim_silence_recorta_los_bordes_con_margen() {
        let rate = 16_000;
        let mut samples = vec![0.0f32; rate / 3];
        // 0.5 s de "voz" (tono a 200 Hz) y 0.4 s de silencio final
        for i in 0..rate / 2 {
            samples.push(0.5 * (2.0 * std::f32::consts::PI * 200.0 * i as f32 / rate as f32).sin());
        }
        samples.extend(std::iter::repeat_n(0.0f32, rate * 4 / 10));

        let (trimmed, offset) = trim_silence(&samples);
        assert!(offset > 0, "el silencio inicial debe recortarse");
        assert!(trimmed.len() < samples.len());
        // El recorte conserva ~20 ms de margen antes de la voz
        let voz_desde = rate / 3;
        assert!((offset as i64 - (voz_desde - 2 * 160) as i64).abs() <= 160);
    }

    #[test]
    fn trim_silence_con_todo_silencia_no_toca_nada() {
        let quiet = vec![0.001f32; 16_000];
        let (trimmed, offset) = trim_silence(&quiet);
        assert_eq!(offset, 0);
        assert_eq!(trimmed, quiet);
    }

    /// Regresión de la app real: con una grabación cuyo largo NO es
    /// múltiplo de los 160 samples del cuadro y voz fuerte hasta el
    /// último cuadro, `to * FRAME` se pasaba del final y la rebanada
    /// panickeaba (rango 27520 sobre 27477 muestras).
    #[test]
    fn trim_silence_no_se_pasa_del_final_con_largo_no_alineado() {
        let rate = 16_000;
        let mut samples = vec![0.0f32; 320]; // silencio inicial (para forzar el recorte)
        for i in 0..15_000 {
            samples.push(0.5 * (2.0 * std::f32::consts::PI * 200.0 * i as f32 / rate as f32).sin());
        }
        assert!(!samples.len().is_multiple_of(160), "la prueba necesita un largo suelto");

        let (trimmed, offset) = trim_silence(&samples);
        assert!(trimmed.len() <= samples.len());
        assert!(!trimmed.is_empty());
        assert_eq!(offset % 160, 0);
    }

    /// Lee un WAV PCM16 mono (el que produce `afconvert`), saltando chunks.
    fn leer_wav16(bytes: &[u8]) -> Vec<f32> {
        let mut pos = 12; // después de "RIFF", tamaño y "WAVE"
        while pos + 8 <= bytes.len() {
            let id = &bytes[pos..pos + 4];
            let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
            if id == b"data" {
                let data = &bytes[pos + 8..(pos + 8 + size).min(bytes.len())];
                return data
                    .chunks_exact(2)
                    .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0)
                    .collect();
            }
            pos += 8 + size + (size % 2);
        }
        panic!("el WAV no trae chunk data");
    }

    /// Pronuncia `texto` con el `say` de macOS y lo devuelve como PCM mono
    /// 16 kHz (archivos temporales; nada se commitea).
    fn vozar(texto: &str) -> Vec<f32> {
        let tmp = std::env::temp_dir().join("ingles-align-calibracion");
        std::fs::create_dir_all(&tmp).unwrap();
        let aiff = tmp.join("voz.aiff");
        let wav = tmp.join("voz.wav");
        for args in [
            vec!["-o", aiff.to_str().unwrap(), texto],
            vec!["-f", "WAVE", "-d", "LEI16@16000", "-c", "1", aiff.to_str().unwrap(), wav.to_str().unwrap()],
        ] {
            let status = std::process::Command::new(if args[0] == "-f" { "afconvert" } else { "say" })
                .args(&args)
                .status()
                .expect("say/afconvert del sistema");
            assert!(status.success());
        }
        leer_wav16(&std::fs::read(&wav).unwrap())
    }

    /// Calibra el umbral de «letra floja» de la UI con voz sintética
    /// (manual, necesita el modelo y macOS):
    ///   cargo test --manifest-path src-tauri/Cargo.toml -- --ignored calibrar_gop -- --nocapture
    ///
    /// Pronuncia palabras que cubren las letras difíciles para
    /// hispanohablantes y muestra la distribución del GOP por letra de
    /// palabras BIEN pronunciadas: el umbral de la UI debe quedar por
    /// debajo de esa distribución para no marcar falsos positivos.
    #[test]
    #[ignore]
    fn calibrar_gop_con_voz_sintetica() {
        let home = std::env::var("HOME").unwrap_or_default();
        let dir = Path::new(&home).join("Library/Application Support/com.ingles.teacher/models");
        if !Aligner::is_available(&dir) {
            eprintln!("Sin modelo de alineación instalado; prueba omitida");
            return;
        }
        let aligner = Aligner::load(&dir).unwrap();

        // Letras difíciles: oclusivas, th, r, grupos consonánticos
        let words = [
            "pencil", "think", "three", "world", "buffer", "apple", "orange",
            "purple", "speech", "birthday", "weather", "brother", "children",
            "yellow", "school", "violet",
        ];

        let mut gops: Vec<(f32, char, String)> = Vec::new();
        for word in words {
            let samples = vozar(word);
            let alignment = aligner.align(&samples, word).unwrap_or_else(|e| panic!("'{word}': {e}"));
            for (ch, span) in alignment.chars.iter().zip(&alignment.spans) {
                gops.push((span.gop, ch.chars().next().unwrap(), word.to_string()));
            }
        }

        gops.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        for (gop, ch, word) in &gops {
            println!("{gop:8.2}  {ch}  {word}");
        }
        let n = gops.len();
        let pct = |q: f32| gops[((n - 1) as f32 * q).round() as usize].0;
        println!(
            "n={n}  min={:.2}  p5={:.2}  p25={:.2}  mediana={:.2}",
            gops[0].0,
            pct(0.05),
            pct(0.25),
            pct(0.5)
        );
    }

    /// Necesita el modelo de alineación en la carpeta de la app y macOS
    /// (`say`/`afconvert`). Se corre a mano:
    ///   cargo test -- --ignored
    ///
    /// Verifica el contrato completo con voz real: el grafo carga, la
    /// alineación cubre el texto y los tramos tienen tiempos sensatos.
    #[test]
    #[ignore]
    fn alinear_voz_real_recupera_las_letras() {
        let home = std::env::var("HOME").unwrap_or_default();
        let dir = Path::new(&home).join("Library/Application Support/com.ingles.teacher/models");
        if !Aligner::is_available(&dir) {
            eprintln!("Sin modelo de alineación instalado; prueba omitida");
            return;
        }

        let tmp = std::env::temp_dir().join("ingles-align-rust-test");
        std::fs::create_dir_all(&tmp).unwrap();
        let aiff = tmp.join("prueba.aiff");
        let wav = tmp.join("prueba.wav");
        for args in [
            vec!["-o", aiff.to_str().unwrap(), "hello world"],
            vec!["-f", "WAVE", "-d", "LEI16@16000", "-c", "1", aiff.to_str().unwrap(), wav.to_str().unwrap()],
        ] {
            let status = std::process::Command::new(if args[0] == "-f" { "afconvert" } else { "say" })
                .args(&args)
                .status()
                .expect("say/afconvert del sistema");
            assert!(status.success());
        }
        let samples = leer_wav16(&std::fs::read(&wav).unwrap());
        // "hello world" dura ~1s; exigimos lo mínimo que pide la app (0.5s)
        assert!(samples.len() > 8_000, "la voz de prueba debe durar ~1s");

        let aligner = Aligner::load(&dir).unwrap();
        let alignment = aligner.align(&samples, "hello world").unwrap();

        // Espacios y comas fuera: solo las 10 letras del texto
        assert_eq!(alignment.chars.join(""), "helloworld");

        // La alineación forzada cubre TODO el texto: un tramo por carácter
        // y la etiqueta de cada tramo es su letra (el blanco final absorbe
        // el silencio de cola en vez de sacrificar las últimas letras)
        let labels: Vec<String> = serde_json::from_str(
            &std::fs::read_to_string(dir.join(LABELS_FILE)).unwrap(),
        )
        .unwrap();
        let tramos: Vec<&str> = alignment.spans.iter().map(|s| labels[s.label].as_str()).collect();
        assert_eq!(tramos.concat(), "helloworld", "tramos alineados: {tramos:?}");

        // Cobertura temporal sensata: arranca al principio y llega casi al final
        let duracion_ms = samples.len() as f32 / 16.0;
        assert!(alignment.spans[0].start_ms < 200);
        assert!(alignment.spans.last().unwrap().end_ms as f32 > duracion_ms * 0.4);
        // Ningún tramo vacío y tiempos ordenados
        for pair in alignment.spans.windows(2) {
            assert!(pair[0].end_ms <= pair[1].start_ms + 1);
        }
        assert!(alignment.spans.iter().all(|s| s.end_ms > s.start_ms));
    }
}