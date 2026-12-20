//! Modelos de conversación (el compañero LLM) que el usuario elige descargar.
//!
//! Viven en HuggingFace (quantizaciones GGUF de Qwen3.5 de unsloth) y cada
//! descarga se verifica con SHA-256 antes de considerarse buena
//! (docs/SEGURIDAD.md). Pesan entre ~0.9 y ~2.6 GB, así que la interfaz
//! muestra las bondades y debilidades de cada uno: el usuario elige según su
//! máquina (memoria disponible, disco y paciencia) antes de descargar.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::AppHandle;

use super::{start_download, DownloadHandle};
use crate::llm;

/// Un modelo del catálogo de conversación
pub struct LlmModel {
    pub id: &'static str,
    pub name: &'static str,
    /// Repositorio de HuggingFace del que se descarga
    pub repo: &'static str,
    pub filename: &'static str,
    pub size_mb: f64,
    pub sha256: &'static str,
    /// Qué es el modelo, en una línea
    pub description: &'static str,
    /// Bondades: por qué elegirlo
    pub pros: &'static [&'static str],
    /// Debilidades: qué se paga a cambio
    pub cons: &'static [&'static str],
    pub recommended: bool,
}

/// Catálogo visible en la interfaz, ordenado de más ligero a más capaz.
/// El usuario decide cuál descargar según su máquina.
pub static LLM_MODELS: &[LlmModel] = &[
    LlmModel {
        id: "qwen3.5-2b-ud-q2-k-xl",
        name: "Qwen3.5 2B · Q2_K_XL (el más ligero)",
        repo: "unsloth/Qwen3.5-2B-GGUF",
        filename: "Qwen3.5-2B-UD-Q2_K_XL.gguf",
        size_mb: 921.8,
        sha256: "dbcf28421dece9c86884f9da5a2291c8214be7920623f1fcb663ed8f58b38ccb",
        description: "Lo mínimo para conversar: para máquinas con poca memoria o poco disco.",
        pros: &[
            "Pesa lo mínimo (~0.9 GB) y funciona en casi cualquier equipo",
            "Suficiente para práctica básica de conversación",
        ],
        cons: &[
            "Calidad claramente menor: más errores y vocabulario pobre",
            "Es la última opción; si tu máquina aguanta, elige el Q4_K_M",
        ],
        recommended: false,
    },
    LlmModel {
        id: "qwen3.5-2b-q4-km",
        name: "Qwen3.5 2B · Q4_K_M",
        repo: "unsloth/Qwen3.5-2B-GGUF",
        filename: "Qwen3.5-2B-Q4_K_M.gguf",
        size_mb: 1221.5,
        sha256: "aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223",
        description: "El equilibrio probado en la app: conversa fluido sin internet.",
        pros: &[
            "Rápido en Apple Silicon (medido: ~46 tokens/s en un M4 Pro)",
            "Ligero en memoria: cómodo en equipos con 8 GB de RAM",
            "Calidad suficiente para conversación diaria",
        ],
        cons: &[
            "Vocabulario y matices más limitados que el 4B",
            "En temas complejos puede simplificar demasiado",
        ],
        recommended: true,
    },
    LlmModel {
        id: "qwen3.5-2b-q8-0",
        name: "Qwen3.5 2B · Q8_0",
        repo: "unsloth/Qwen3.5-2B-GGUF",
        filename: "Qwen3.5-2B-Q8_0.gguf",
        size_mb: 1918.8,
        sha256: "1b04acba824817554f4ce23639bc8495ff70453b8fcb047900c731521021f2c1",
        description: "Casi la calidad completa del 2B: el mismo cerebro, menos compresión.",
        pros: &[
            "Respuestas más estables, con menos errores gramaticales",
            "Sigue siendo ligero: el modelo es el mismo 2B",
        ],
        cons: &[
            "Pesa ~1.9 GB (vs ~1.2 GB del Q4_K_M) y va algo más lento",
            "En conversación breve la mejora se nota poco",
        ],
        recommended: false,
    },
    LlmModel {
        id: "qwen3.5-4b-q4-km",
        name: "Qwen3.5 4B · Q4_K_M",
        repo: "unsloth/Qwen3.5-4B-GGUF",
        filename: "Qwen3.5-4B-Q4_K_M.gguf",
        size_mb: 2614.0,
        sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
        description: "El más capaz: conversaciones más ricas y mejor contexto.",
        pros: &[
            "Mejor vocabulario, gramática y comprensión de lo que dices",
            "Sigue mejor las correcciones y los temas de la charla",
        ],
        cons: &[
            "Pide 16 GB de RAM (o más) para ir cómodo",
            "Unas dos veces más lento que el 2B",
            "La descarga pesa ~2.6 GB",
        ],
        recommended: false,
    },
];

/// Lo que ve la interfaz sobre cada modelo de conversación
#[derive(Debug, Clone, Serialize)]
pub struct LlmModelInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Bondades: por qué elegirlo
    pub pros: Vec<String>,
    /// Debilidades: qué se paga a cambio
    pub cons: Vec<String>,
    pub filename: String,
    pub size_mb: f64,
    pub is_downloaded: bool,
    pub is_downloading: bool,
    pub download_progress: f64,
    /// Es el que usa el compañero ahora mismo
    pub is_active: bool,
    pub is_recommended: bool,
}

/// Administra los modelos de conversación: qué hay descargado, qué se está
/// bajando y cuál está en uso. Comparte carpeta con los modelos de voz.
pub struct LlmManager {
    dir: PathBuf,
    active: Mutex<Option<String>>,
    downloads: Arc<Mutex<HashMap<String, DownloadHandle>>>,
}

impl LlmManager {
    pub fn new(dir: PathBuf) -> Self {
        let active = read_active(&dir);
        Self {
            dir,
            active: Mutex::new(active),
            downloads: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// El .gguf que se usaría ahora: el elegido en la interfaz o, si no hay
    /// selección (o la seleccionada ya no está), el primer .gguf del disco.
    /// El fallback conserva la compatibilidad con las copias manuales.
    pub fn effective_path(&self) -> Option<PathBuf> {
        if let Some(id) = self.active_id() {
            if let Some(model) = find(&id) {
                let path = self.dir.join(model.filename);
                if path.is_file() {
                    return Some(path);
                }
            }
        }
        llm::find_model(&self.dir)
    }

    /// Modelo marcado como activo, si existe
    pub fn active_id(&self) -> Option<String> {
        self.active.lock().ok().and_then(|a| a.clone())
    }

    pub fn list(&self) -> Vec<LlmModelInfo> {
        let effective = self.effective_path();
        let downloads = self.downloads.lock().ok();

        LLM_MODELS
            .iter()
            .map(|model| {
                let path = self.dir.join(model.filename);
                let (downloading, progress) = match downloads
                    .as_ref()
                    .and_then(|d| d.get(model.id))
                {
                    Some(handle) => {
                        let value = handle.progress.load(Ordering::SeqCst);
                        ((0..=99).contains(&value), value as f64)
                    }
                    None => (false, 0.0),
                };

                LlmModelInfo {
                    id: model.id.to_string(),
                    name: model.name.to_string(),
                    description: model.description.to_string(),
                    pros: model.pros.iter().map(|&s| s.to_string()).collect(),
                    cons: model.cons.iter().map(|&s| s.to_string()).collect(),
                    filename: model.filename.to_string(),
                    size_mb: model.size_mb,
                    is_downloaded: path.is_file(),
                    is_downloading: downloading,
                    download_progress: progress,
                    is_active: effective.as_ref() == Some(&path),
                    is_recommended: model.recommended,
                }
            })
            .collect()
    }

    /// Empieza la descarga en segundo plano. Emite `llm-download-progress`,
    /// `llm-download-complete` y `llm-models-updated`.
    pub fn download(&self, app: AppHandle, id: &str) -> Result<(), String> {
        let model = find(id).ok_or_else(|| format!("Modelo de conversación desconocido: {id}"))?;
        let url = format!(
            "https://huggingface.co/{}/resolve/main/{}",
            model.repo, model.filename
        );
        start_download(
            &app,
            &self.dir,
            &self.downloads,
            model.id,
            model.filename,
            &url,
            model.sha256,
            (
                "llm-download-progress",
                "llm-download-complete",
                "llm-models-updated",
            ),
        )
    }

    /// Pide cancelar una descarga en curso (borra el archivo parcial)
    pub fn cancel(&self, id: &str) -> Result<(), String> {
        let handles = self
            .downloads
            .lock()
            .map_err(|_| "Estado de descargas bloqueado")?;
        let handle = handles
            .get(id)
            .ok_or_else(|| format!("No hay ninguna descarga de {id} en curso"))?;
        handle.cancelled.store(true, Ordering::SeqCst);
        Ok(())
    }

    /// Marca un modelo como el que usa el compañero (debe estar descargado)
    pub fn select(&self, id: &str) -> Result<(), String> {
        let model = find(id).ok_or_else(|| format!("Modelo de conversación desconocido: {id}"))?;
        if !self.dir.join(model.filename).is_file() {
            return Err(format!("El modelo {} no esta descargado", model.id))
        }

        let mut active = self
            .active
            .lock()
            .map_err(|_| "Estado de modelos bloqueado")?;
        *active = Some(model.id.to_string());
        write_active(&self.dir, model.id);
        Ok(())
    }

    /// Borra un modelo descargado
    pub fn delete(&self, id: &str) -> Result<(), String> {
        let model = find(id).ok_or_else(|| format!("Modelo de conversación desconocido: {id}"))?;
        let path = self.dir.join(model.filename);
        if !path.is_file() {
            return Err(format!("El modelo {} no esta descargado", model.id))
        }

        let mut active = self
            .active
            .lock()
            .map_err(|_| "Estado de modelos bloqueado")?;
        std::fs::remove_file(&path).map_err(|e| format!("No se pudo borrar el modelo: {e}"))?;
        if active.as_deref() == Some(model.id) {
            *active = None;
            write_active(&self.dir, "");
        }
        Ok(())
    }
}

fn find(id: &str) -> Option<&'static LlmModel> {
    LLM_MODELS.iter().find(|model| model.id == id)
}

/// El modelo en uso se recuerda entre sesiones (separado del de voz)
fn active_file(dir: &Path) -> PathBuf {
    dir.join("llm-active.json")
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

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ingles-llm-catalogo-{name}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn el_catalogo_no_repite_ids() {
        let mut ids: Vec<&str> = LLM_MODELS.iter().map(|m| m.id).collect();
        let before = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), before);
    }

    #[test]
    fn todos_los_modelos_tienen_hash_y_archivo_gguf() {
        for model in LLM_MODELS {
            assert_eq!(model.sha256.len(), 64, "{}", model.id);
            assert!(model.filename.ends_with(".gguf"), "{}", model.id);
            // El buscador del worker ignora los mmproj; el catálogo nunca
            // debe ofrecerlos como modelos de texto
            assert!(!model.filename.starts_with("mmproj"), "{}", model.id);
            assert!(model.size_mb > 0.0, "{}", model.id);
            assert!(model.repo.contains('/'), "{}", model.id);
        }
    }

    #[test]
    fn cada_modelo_explica_sus_bondades_y_debilidades() {
        // El usuario elige según su máquina: ninguna entrada puede venir
        // sin decir qué gana y qué paga a cambio
        for model in LLM_MODELS {
            assert!(!model.description.is_empty(), "{}", model.id);
            assert!(!model.pros.is_empty(), "faltan bondades en {}", model.id);
            assert!(
                !model.cons.is_empty(),
                "faltan debilidades en {}",
                model.id
            );
        }
    }

    #[test]
    fn hay_un_modelo_recomendado() {
        assert_eq!(LLM_MODELS.iter().filter(|m| m.recommended).count(), 1);
    }

    #[test]
    fn el_modelo_en_uso_se_guarda_y_se_lee() {
        let dir = temp_dir("activo");
        assert!(read_active(&dir).is_none());
        write_active(&dir, "qwen3.5-2b-q8-0");
        assert_eq!(read_active(&dir).as_deref(), Some("qwen3.5-2b-q8-0"));
        // Un id que no existe en el catálogo no se acepta
        write_active(&dir, "no-existe");
        assert!(read_active(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn el_manager_refleja_lo_descargado_y_lo_elegido() {
        let dir = temp_dir("manager");
        let manager = LlmManager::new(dir.clone());

        // Sin nada descargado: nadie está «en uso»
        let lista = manager.list();
        assert_eq!(lista.len(), LLM_MODELS.len());
        assert!(lista.iter().all(|m| !m.is_downloaded && !m.is_active));
        assert_eq!(manager.effective_path(), None);

        // No se puede elegir lo que no se ha descargado
        assert!(manager.select("qwen3.5-2b-q4-km").is_err());

        // Simular una descarga terminada: el archivo aparece en disco
        let model = find("qwen3.5-2b-q4-km").unwrap();
        std::fs::write(dir.join(model.filename), b"fake").unwrap();
        assert!(
            manager
                .list()
                .iter()
                .any(|m| m.id == "qwen3.5-2b-q4-km" && m.is_downloaded),
            "el archivo en disco debe verse como descargado"
        );

        // Al elegirlo pasa a «en uso» y effective_path lo señala
        manager.select("qwen3.5-2b-q4-km").unwrap();
        assert_eq!(manager.active_id().as_deref(), Some("qwen3.5-2b-q4-km"));
        assert_eq!(manager.effective_path(), Some(dir.join(model.filename)));
        assert!(manager.list().iter().any(|m| m.is_active));

        // Borrarlo limpia la selección
        manager.delete("qwen3.5-2b-q4-km").unwrap();
        assert_eq!(manager.active_id(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sin_seleccion_se_usa_el_primer_gguf_del_disco() {
        // Compatibilidad con el modelo copiado a mano (lo que había antes
        // del catálogo): effective_path lo encuentra aunque no esté «elegido»
        let dir = temp_dir("manual");
        std::fs::write(dir.join("Qwen3.5-2B-Q4_K_M.gguf"), b"fake").unwrap();
        let manager = LlmManager::new(dir.clone());
        assert_eq!(
            manager.effective_path(),
            Some(dir.join("Qwen3.5-2B-Q4_K_M.gguf"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}