//! Diccionario fonético: CMU Pronouncing Dictionary (dominio público).
//!
//! Se incrusta en el binario al compilar (`include_str!`) para que la
//! fonemización funcione sin internet ni descargas adicionales.
//!
//! Formato del archivo (una palabra por línea, clave en minúsculas):
//! `hello HH AH0 L OW1` — la palabra seguida de sus fonemas ARPAbet con
//! estrés (0, 1, 2). Una palabra puede tener varias pronunciaciones,
//! marcadas con `(N)`: `a(2) EY1`.

use std::collections::HashMap;
use std::sync::OnceLock;

/// Texto completo del diccionario, incrustado en tiempo de compilación.
const CMUDICT: &str = include_str!("../../data/cmudict.dict");

/// palabra -> variantes de pronunciación (cada una = lista de fonemas ARPAbet).
type Dict = HashMap<&'static str, Vec<Vec<&'static str>>>;

fn load() -> Dict {
    let mut dict: Dict = HashMap::with_capacity(140_000);
    for line in CMUDICT.lines() {
        let mut fields = line.split_whitespace();
        let Some(word) = fields.next() else { continue };
        let phones: Vec<&'static str> = fields.collect();
        if phones.is_empty() {
            continue;
        }
        // La clave puede traer el número de variante: "a(2)" -> "a"
        let key = word.split('(').next().unwrap_or(word);
        dict.entry(key).or_default().push(phones);
    }
    dict
}

fn dict() -> &'static Dict {
    static DICT: OnceLock<Dict> = OnceLock::new();
    DICT.get_or_init(load)
}

/// Normaliza una palabra que viene del usuario o del reconocimiento de voz:
/// minúsculas y sin puntuación alrededor. Los apóstrofes y guiones internos
/// se conservan porque existen en el diccionario ('bout, mother-in-law).
pub fn normalize(word: &str) -> String {
    word.trim()
        .chars()
        .filter(|c| {
            !matches!(
                c,
                '.' | ',' | '!' | '?' | ';' | ':' | '"' | '\u{2018}' | '\u{2019}' | '\u{201C}'
                    | '\u{201D}'
            )
        })
        .collect::<String>()
        .to_lowercase()
}

/// Todas las variantes de pronunciación de una palabra (lista vacía si no
/// existe en el diccionario).
pub fn variants(word: &str) -> Vec<Vec<String>> {
    match dict().get(normalize(word).as_str()) {
        Some(variants) => variants
            .iter()
            .map(|phones| phones.iter().map(|p| (*p).to_string()).collect())
            .collect(),
        None => Vec::new(),
    }
}

/// Cuántas palabras distintas tiene el diccionario (salud de los datos).
pub fn len() -> usize {
    dict().len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_diccionario_se_carga_completo() {
        // El CMU tiene ~134k palabras; si el include_str! se rompiera,
        // esto fallaría en vez de descubrirlo en producción
        assert!(
            len() > 100_000,
            "diccionario sospechosamente pequeño: {}",
            len()
        );
    }

    #[test]
    fn busca_palabras_con_sus_fonemas() {
        // "hello" tiene dos pronunciaciones reales en el CMU (həˈloʊ / hɛˈloʊ)
        let v = variants("hello");
        assert_eq!(v.len(), 2);
        let esperada = vec![
            "HH".to_string(),
            "AH0".to_string(),
            "L".to_string(),
            "OW1".to_string(),
        ];
        assert!(v.contains(&esperada), "variantes: {v:?}");
    }

    #[test]
    fn normaliza_mayusculas_y_puntuacion() {
        let limpio = variants("hello");
        assert_eq!(variants("Hello."), limpio);
        assert_eq!(variants("HELLO!"), limpio);
        assert_eq!(variants("  hello  "), limpio);
        assert!(!limpio.is_empty());
    }

    #[test]
    fn conserva_apostrofes_internos() {
        // 'bout existe en el diccionario con su apóstrofo inicial
        assert!(!variants("'bout").is_empty());
    }

    #[test]
    fn una_palabra_puede_tener_variantes() {
        // "a" tiene entradas con variante en el CMU (a(2), ...); deben salir
        let v = variants("a");
        assert!(!v.is_empty());
        assert!(v.iter().all(|phones| !phones.is_empty()));
    }

    #[test]
    fn palabra_inexistente_devuelve_lista_vacia() {
        assert!(variants("zzxyqww").is_empty());
        assert!(variants("").is_empty());
    }
}