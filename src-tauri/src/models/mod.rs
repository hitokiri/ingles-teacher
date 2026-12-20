//! Modelos que el usuario elige descargar: los de reconocimiento de voz
//! (aquí) y los de conversación / el compañero (`llm`).
//!
//! Los de voz viven en HuggingFace (`ggerganov/whisper.cpp`) y cada descarga se
//! verifica con SHA-256 antes de considerarse buena (docs/SEGURIDAD.md). Los
//! modelos son `.en`: optimizados para ingles, que es lo que se va a practicar.

pub mod llm;

use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};

/// Repositorio de HuggingFace del que se descargan los modelos
pub const REPO: &str = "ggerganov/whisper.cpp";

/// Un modelo del catalogo
pub struct WhisperModel {
    pub id: &'static str,
    pub name: &'static str,
    pub filename: &'static str,
    pub size_mb: f64,
    pub sha256: &'static str,
    pub description: &'static str,
    pub recommended: bool,
}

/// Catalogo visible en la interfaz. El usuario decide cual descargar.
pub static MODELS: &[WhisperModel] = &[
    WhisperModel {
        id: "tiny",
        name: "Tiny",
        filename: "ggml-tiny.en.bin",
        size_mb: 77.7,
        sha256: "921e4cf8686fdd993dcd081a5da5b6c365bfde1162e72b08d75ac75289920b1f",
        description: "El mas rapido. Precision baja: sirve para probar el pipeline.",
        recommended: false,
    },
    WhisperModel {
        id: "base",
        name: "Base",
        filename: "ggml-base.en.bin",
        size_mb: 148.0,
        sha256: "a03779c86df3323075f5e796cb2ce5029f00ec8869eee3fdfb897afe36c6d002",
        description: "Rapido y suficiente para frases claras.",
        recommended: false,
    },
    WhisperModel {
        id: "small",
        name: "Small",
        filename: "ggml-small.en.bin",
        size_mb: 487.6,
        sha256: "c6138d6d58ecc8322097e0f987c32f1be8bb0a18532a3f88f734d1bbf9c41e5d",
        description: "Buen equilibrio entre precision y velocidad. Recomendado.",
        recommended: true,
    },
    WhisperModel {
        id: "medium",
        name: "Medium",
        filename: "ggml-medium.en.bin",
        size_mb: 1533.8,
        sha256: "cc37e93478338ec7700281a7ac30a10128929eb8f427dda2e865faa8f6da4356",
        description: "Mas preciso con acentos; tarda mas por frase.",
        recommended: false,
    },
    WhisperModel {
        id: "turbo",
        name: "Large v3 Turbo",
        filename: "ggml-large-v3-turbo.bin",
        size_mb: 1624.6,
        sha256: "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69",
        description: "El mas preciso (multilinguiste); el mas pesado.",
        recommended: false,
    },
];

/// Lo que ve la interfaz sobre cada modelo
#[derive(Debug, Clone, Serialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub filename: String,
    pub size_mb: f64,
    pub is_downloaded: bool,
    pub is_downloading: bool,
    pub download_progress: f64,
    pub is_active: bool,
    pub is_recommended: bool,
}

pub(crate) struct DownloadHandle {
    pub(crate) progress: Arc<AtomicI32>,
    pub(crate) cancelled: Arc<AtomicBool>,
}

/// Administra la carpeta de modelos: que hay descargado, que se esta bajando y cual esta activo.
pub struct ModelManager {
    dir: PathBuf,
    active: Mutex<Option<String>>,
    /// `Arc` para que la tarea de descarga pueda liberar su handle al terminar
    downloads: Arc<Mutex<HashMap<String, DownloadHandle>>>,
}

impl ModelManager {
    pub fn new(dir: PathBuf) -> Self {
        let active = read_active(&dir);
        Self {
            dir,
            active: Mutex::new(active),
            downloads: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Carpeta donde viven los modelos (la comparten el catálogo de
    /// descargas y el modelo de alineación forzada).
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Modelo marcado como activo, si existe en disco
    pub fn active_id(&self) -> Option<String> {
        self.active.lock().ok().and_then(|a| a.clone())
    }

    /// Ruta del archivo del modelo activo (si esta descargado)
    pub fn active_path(&self) -> Option<PathBuf> {
        let id = self.active_id()?;
        let model = find(&id)?;
        let path = self.dir.join(model.filename);
        path.is_file().then_some(path)
    }

    pub fn list(&self) -> Vec<ModelInfo> {
        let active = self.active_id();
        let downloads = self.downloads.lock().ok();

        MODELS
            .iter()
            .map(|model| {
                let path = self.dir.join(model.filename);
                let (downloading, progress) = match downloads.as_ref().and_then(|d| d.get(model.id)) {
                    Some(handle) => {
                        let value = handle.progress.load(Ordering::SeqCst);
                        ((0..=99).contains(&value), value as f64)
                    }
                    None => (false, 0.0),
                };

                ModelInfo {
                    id: model.id.to_string(),
                    name: model.name.to_string(),
                    description: model.description.to_string(),
                    filename: model.filename.to_string(),
                    size_mb: model.size_mb,
                    is_downloaded: path.is_file(),
                    is_downloading: downloading,
                    download_progress: progress,
                    is_active: active.as_deref() == Some(model.id),
                    is_recommended: model.recommended,
                }
            })
            .collect()
    }

    /// Empieza la descarga en segundo plano. Emite `model-download-progress`,
    /// `model-download-complete` y `models-updated`.
    pub fn download(&self, app: AppHandle, id: &str) -> Result<(), String> {
        let model = find(id).ok_or_else(|| format!("Modelo desconocido: {id}"))?;
        let url = format!("https://huggingface.co/{REPO}/resolve/main/{}", model.filename);
        start_download(
            &app,
            &self.dir,
            &self.downloads,
            model.id,
            model.filename,
            &url,
            model.sha256,
            (
                "model-download-progress",
                "model-download-complete",
                "models-updated",
            ),
        )
    }

    /// Pide.cancelar una descarga en curso (borra el archivo parcial)
    pub fn cancel(&self, id: &str) -> Result<(), String> {
        let handles = self.downloads.lock().map_err(|_| "Estado de descargas bloqueado")?;
        let handle = handles
            .get(id)
            .ok_or_else(|| format!("No hay ninguna descarga de {id} en curso"))?;
        handle.cancelled.store(true, Ordering::SeqCst);
        Ok(())
    }

    /// Marca un modelo como activo (debe estar descargado)
    pub fn select(&self, id: &str) -> Result<(), String> {
        let model = find(id).ok_or_else(|| format!("Modelo desconocido: {id}"))?;
        if !self.dir.join(model.filename).is_file() {
            return Err(format!("El modelo {} no esta descargado", model.id))
        }

        let mut active = self.active.lock().map_err(|_| "Estado de modelos bloqueado")?;
        *active = Some(model.id.to_string());
        write_active(&self.dir, model.id);
        Ok(())
    }

    /// Borra un modelo descargado
    pub fn delete(&self, id: &str) -> Result<(), String> {
        let model = find(id).ok_or_else(|| format!("Modelo desconocido: {id}"))?;
        let path = self.dir.join(model.filename);
        if !path.is_file() {
            return Err(format!("El modelo {} no esta descargado", model.id))
        }

        let mut active = self.active.lock().map_err(|_| "Estado de modelos bloqueado")?;
        std::fs::remove_file(&path).map_err(|e| format!("No se pudo borrar el modelo: {e}"))?;
        if active.as_deref() == Some(model.id) {
            *active = None;
            write_active(&self.dir, "");
        }
        Ok(())
    }
}

fn find(id: &str) -> Option<&'static WhisperModel> {
    MODELS.iter().find(|model| model.id == id)
}

/// Descarga con reanudacion, progreso y verificacion SHA-256 al final.
// Los nueve argumentos son el contrato de la descarga (origen, destino,
// verificacion, senales, evento de progreso y emision); aplanarlos seria peor.
#[allow(clippy::too_many_arguments)]
async fn download_file(
    url: &str,
    partial: &Path,
    final_path: &Path,
    expected_sha: &str,
    progress: &AtomicI32,
    cancelled: &AtomicBool,
    app: &AppHandle,
    model_id: &str,
    progress_event: &str,
) -> Result<(), String> {
    let client = reqwest::Client::new();

    let total = client
        .head(url)
        .send()
        .await
        .ok()
        .and_then(|response| response.content_length())
        .unwrap_or(0);

    let resume_from = std::fs::metadata(partial).map(|m| m.len()).unwrap_or(0);
    let mut request = client.get(url);
    if resume_from > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={resume_from}-"));
    }

    let mut response = request
        .send()
        .await
        .map_err(|e| format!("No se pudo empezar la descarga: {e}"))?;
    if !response.status().is_success() {
        return Err(format!("El servidor respondio {}", response.status()))
    }

    let mut file = File::options()
        .create(true)
        .write(true)
        .append(resume_from > 0)
        .open(partial)
        .map_err(|e| format!("No se pudo escribir el archivo: {e}"))?;

    // Si se reanuda, el hash se recalcula desde el principio
    let mut hasher = Sha256::new();
    if resume_from > 0 {
        let mut existing =
            File::open(partial).map_err(|e| format!("No se pudo leer lo descargado: {e}"))?;
        std::io::copy(&mut existing, &mut hasher)
            .map_err(|e| format!("No se pudo verificar lo descargado: {e}"))?;
    }

    let mut done = resume_from;
    let mut last_percent = -1;

    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("La descarga se corto: {e}"))?
    {
        if cancelled.load(Ordering::SeqCst) {
            drop(file);
            let _ = std::fs::remove_file(partial);
            return Err("Descarga cancelada".to_string())
        }

        file.write_all(&chunk)
            .map_err(|e| format!("No se pudo escribir el archivo: {e}"))?;
        hasher.update(&chunk);
        done += chunk.len() as u64;

        // 100 se reserva para cuando el archivo este completo y verificado
        let percent = done
            .saturating_mul(100)
            .checked_div(total)
            .map(|p| (p as i32).min(99))
            .unwrap_or(0);
        if percent != last_percent {
            last_percent = percent;
            progress.store(percent, Ordering::SeqCst);
            let _ = app.emit(
                progress_event,
                serde_json::json!({ "id": model_id, "downloaded": done, "total": total, "percentage": percent }),
            );
        }
    }

    drop(file);

    let digest = format!("{:x}", hasher.finalize());
    if digest != expected_sha {
        let _ = std::fs::remove_file(partial);
        return Err("El archivo no coincide con el SHA-256 esperado; se descarto".to_string())
    }

    std::fs::rename(partial, final_path).map_err(|e| format!("No se pudo terminar la descarga: {e}"))?;
    progress.store(100, Ordering::SeqCst);
    let _ = app.emit(
        progress_event,
        serde_json::json!({ "id": model_id, "downloaded": done, "total": total, "percentage": 100 }),
    );
    log::info!("Modelo {} descargado y verificado", model_id);
    Ok(())
}

/// Arranque comun de una descarga de modelo: rechaza duplicados, crea la
/// carpeta, registra el handle y lanza el trabajo en segundo plano
/// (descarga con reanudacion + verificacion SHA-256 + eventos de progreso y
/// resultado). Lo usan los dos catalogos —voz y conversacion— para que se
/// comporten exactamente igual.
// Los ocho argumentos son el contrato del arranque (donde, que, y con que
// eventos se anuncia); aplanarlos seria peor.
#[allow(clippy::too_many_arguments)]
pub(crate) fn start_download(
    app: &AppHandle,
    dir: &Path,
    downloads: &Arc<Mutex<HashMap<String, DownloadHandle>>>,
    model_id: &str,
    filename: &str,
    url: &str,
    expected_sha: &str,
    events: (&'static str, &'static str, &'static str),
) -> Result<(), String> {
    if dir.join(filename).is_file() {
        return Err(format!("El modelo {model_id} ya esta descargado"))
    }
    {
        let handles = downloads.lock().map_err(|_| "Estado de descargas bloqueado")?;
        if handles.contains_key(model_id) {
            return Err(format!("El modelo {model_id} ya se esta descargando"))
        }
    }

    std::fs::create_dir_all(dir)
        .map_err(|e| format!("No se pudo crear la carpeta de modelos: {e}"))?;

    let progress = Arc::new(AtomicI32::new(0));
    let cancelled = Arc::new(AtomicBool::new(false));
    downloads
        .lock()
        .map_err(|_| "Estado de descargas bloqueado")?
        .insert(
            model_id.to_string(),
            DownloadHandle {
                progress: progress.clone(),
                cancelled: cancelled.clone(),
            },
        );

    let final_path = dir.join(filename);
    let partial_path = dir.join(format!("{filename}.partial"));
    let expected_sha = expected_sha.to_string();
    let model_id = model_id.to_string();
    let url = url.to_string();
    let downloads = Arc::clone(downloads);
    let app = app.clone();
    let (progress_event, complete_event, updated_event) = events;

    // OJO: se llama desde un comando sincrono (hilo principal, sin runtime de
    // Tokio). `tokio::spawn` paniquearia ahi; hay que usar el runtime que
    // gestiona Tauri, que existe en cualquier hilo.
    tauri::async_runtime::spawn(async move {
        let result = download_file(
            &url,
            &partial_path,
            &final_path,
            &expected_sha,
            &progress,
            &cancelled,
            &app,
            &model_id,
            progress_event,
        )
        .await;

        // Terminó (bien o mal): se libera el handle para que la lista
        // vuelva al estado de reposo
        if let Ok(mut handles) = downloads.lock() {
            handles.remove(&model_id);
        }

        let payload = match result {
            Ok(()) => serde_json::json!({ "id": model_id, "ok": true }),
            Err(error) => {
                log::error!("Descarga de {} fallo: {}", model_id, error);
                serde_json::json!({ "id": model_id, "ok": false, "error": error })
            }
        };
        let _ = app.emit(complete_event, payload);
        let _ = app.emit(updated_event, ());
    });

    Ok(())
}

/// El modelo activo se recuerda entre sesiones en un archivo pequeno
fn active_file(dir: &Path) -> PathBuf {
    dir.join("active.json")
}

fn read_active(dir: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(active_file(dir)).ok()?;
    #[derive(serde::Deserialize)]
    struct Active {
        id: String,
    }
    let parsed: Active = serde_json::from_str(&raw).ok()?;
    find(&parsed.id).map(|model| model.id.to_string())
}

fn write_active(dir: &Path, id: &str) {
    let payload = serde_json::json!({ "id": id });
    let _ = std::fs::write(active_file(dir), payload.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_catalogo_no_repite_ids() {
        let mut ids: Vec<&str> = MODELS.iter().map(|m| m.id).collect();
        let before = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), before);
    }

    #[test]
    fn todos_los_modelos_tienen_hash_y_archivo() {
        for model in MODELS {
            assert_eq!(model.sha256.len(), 64, "{}", model.id);
            assert!(model.filename.starts_with("ggml-"), "{}", model.id);
            assert!(model.size_mb > 0.0, "{}", model.id);
        }
    }

    #[test]
    fn hay_un_modelo_recomendado() {
        assert_eq!(MODELS.iter().filter(|m| m.recommended).count(), 1);
    }

    /// Regresion del crash "Descargar": el comando sincrono corre en el hilo
    /// principal, sin contexto de Tokio. `tokio::spawn` paniquea ahi (y al no
    /// poder desplegar la pila por el callback de Obj-C, la app aborta).
    /// `tauri::async_runtime::spawn` si funciona desde cualquier hilo.
    #[test]
    fn el_runtime_de_tauri_acepta_tareas_desde_cualquier_hilo() {
        let (tx, rx) = std::sync::mpsc::channel();
        tauri::async_runtime::spawn(async move {
            let _ = tx.send(true);
        });
        assert!(rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap_or(false));
    }

    #[test]
    fn el_archivo_de_modelo_activo_se_guarda_y_se_lee() {
        let dir = std::env::temp_dir().join(format!("strata-modelos-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);

        assert!(read_active(&dir).is_none());
        write_active(&dir, "small");
        assert_eq!(read_active(&dir).as_deref(), Some("small"));

        // Un id que no existe en el catalogo no se acepta
        write_active(&dir, "no-existe");
        assert!(read_active(&dir).is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}