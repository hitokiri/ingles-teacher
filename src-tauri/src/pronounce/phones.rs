//! Tabla de fonemas ARPAbet: conversión a IPA para mostrar al usuario
//! (el plan §5.2 pide IPA, no ARPAbet, en la interfaz), pares de confusión
//! típicos de hispanohablantes (§5.3) y consejos articulares (§5.5).

use std::collections::HashSet;
use std::sync::OnceLock;

/// ARPAbet (sin cifra de estrés) -> IPA. Aproximación para display.
const IPA: &[(&str, &str)] = &[
    ("AA", "ɑː"),
    ("AE", "æ"),
    ("AH", "ʌ"),
    ("AO", "ɔː"),
    ("AW", "aʊ"),
    ("AY", "aɪ"),
    ("EH", "ɛ"),
    ("ER", "ɝ"),
    ("EY", "eɪ"),
    ("IH", "ɪ"),
    ("IY", "iː"),
    ("OW", "oʊ"),
    ("OY", "ɔɪ"),
    ("UH", "ʊ"),
    ("UW", "uː"),
    ("B", "b"),
    ("CH", "tʃ"),
    ("D", "d"),
    ("DH", "ð"),
    ("F", "f"),
    ("G", "ɡ"),
    ("HH", "h"),
    ("JH", "dʒ"),
    ("K", "k"),
    ("L", "l"),
    ("M", "m"),
    ("N", "n"),
    ("NG", "ŋ"),
    ("P", "p"),
    ("R", "ɹ"),
    ("S", "s"),
    ("SH", "ʃ"),
    ("T", "t"),
    ("TH", "θ"),
    ("V", "v"),
    ("W", "w"),
    ("Y", "j"),
    ("Z", "z"),
];

const VOWELS: &[&str] = &[
    "AA", "AE", "AH", "AO", "AW", "AY", "EH", "ER", "EY", "IH", "IY", "OW", "OY", "UH", "UW",
];

/// Quita la cifra de estrés de un fonema: "AH0" -> "AH".
pub fn base(phone: &str) -> &str {
    phone.trim_end_matches(|c: char| c.is_ascii_digit())
}

/// ¿Es vocal?
pub fn is_vowel(phone: &str) -> bool {
    VOWELS.contains(&base(phone))
}

/// IPA de un fonema con su estrés (el 1 se marca con ˈ delante).
pub fn ipa(phone: &str) -> String {
    let stressed = phone.ends_with('1');
    let symbol = IPA
        .iter()
        .find(|(p, _)| *p == base(phone))
        .map(|(_, s)| *s)
        .unwrap_or("?");
    if stressed {
        format!("ˈ{symbol}")
    } else {
        symbol.to_string()
    }
}

/// IPA de una palabra completa: ["HH","AH0","L","OW1"] -> "hʌlˈoʊ".
pub fn word_ipa(phones: &[String]) -> String {
    phones.iter().map(|p| ipa(p)).collect()
}

/// Confusiones típicas de hispanohablantes (PLAN §5.3), sin orden.
fn typical_pairs() -> &'static HashSet<(&'static str, &'static str)> {
    static PAIRS: OnceLock<HashSet<(&'static str, &'static str)>> = OnceLock::new();
    PAIRS.get_or_init(|| {
        [
            ("TH", "S"),  // think -> sink
            ("TH", "T"),  // think -> tink
            ("DH", "Z"),  // this -> zis
            ("DH", "D"),  // this -> dis
            ("SH", "CH"), // she -> che
            ("V", "B"),   // very ->bery
            ("W", "G"),   // we -> ge
            ("W", "B"),   // we -> be
            ("IH", "IY"), // ship <-> sheep (largo/corto)
            ("AE", "EH"), // bat -> bet
            ("AE", "AH"), // cat -> cut
            ("NG", "N"),  // sing -> sin
        ]
        .into_iter()
        .collect()
    })
}

/// ¿Es una confusión típica es->en? (sin importar el orden)
pub fn is_typical(expected: &str, heard: &str) -> bool {
    let (a, b) = (base(expected), base(heard));
    if a == b {
        return false;
    }
    let pairs = typical_pairs();
    pairs.contains(&(a, b)) || pairs.contains(&(b, a))
}

/// Pares de fonemas cercanos articulatoriamente (misma clase): pesan menos
/// que una sustitución arbitraria pero más que una confusión típica.
fn related_pairs() -> &'static HashSet<(&'static str, &'static str)> {
    static PAIRS: OnceLock<HashSet<(&'static str, &'static str)>> = OnceLock::new();
    PAIRS.get_or_init(|| {
        [
            // Sordos/sonoros correlates
            ("B", "P"),
            ("D", "T"),
            ("G", "K"),
            ("V", "F"),
            ("Z", "S"),
            ("DH", "TH"),
            ("JH", "CH"),
            ("B", "V"),
            ("G", "JH"),
            // Nasales (mismo lugar, distinto punto de articulación)
            ("M", "N"),
            ("M", "NG"),
            ("N", "NG"),
            // Vocales cercanas
            ("AE", "EH"),
            ("AE", "AH"),
            ("AH", "UH"),
            ("AH", "ER"),
            ("IH", "EH"),
            ("IH", "AH"),
            ("UH", "UW"),
            ("AO", "AH"),
            ("OW", "UW"),
        ]
        .into_iter()
        .collect()
    })
}

/// ¿Son fonemas de la misma clase articulatoria? (sin orden)
pub fn is_related(expected: &str, heard: &str) -> bool {
    let (a, b) = (base(expected), base(heard));
    if a == b {
        return false;
    }
    let pairs = related_pairs();
    pairs.contains(&(a, b)) || pairs.contains(&(b, a))
}

/// Nombre amigable de un fonema para quien no lee IPA: cómo suena y con
/// qué palabra en inglés se escribe. La interfaz arma con él las frases
/// explícitas («dijiste la «s» de «sun» en vez de…»).
pub fn sound_name(phone: &str) -> String {
    const NAMES: &[(&str, &str)] = &[
        ("AA", "la «a» abierta de «father»"),
        ("AE", "la «a» corta de «cat»"),
        ("AH", "la «a» débil de «about»"),
        ("AO", "la «o» de «law»"),
        ("AW", "el «au» de «cow»"),
        ("AY", "el «ai» de «eye»"),
        ("EH", "la «e» de «bed»"),
        ("ER", "la «er» de «her»"),
        ("EY", "el «ey» de «say»"),
        ("IH", "la «i» corta de «sit»"),
        ("IY", "la «i» larga de «see»"),
        ("OW", "la «o» de «go»"),
        ("OY", "el «oy» de «boy»"),
        ("UH", "la «u» corta de «book»"),
        ("UW", "la «u» de «blue»"),
        ("B", "la «b» de «boy»"),
        ("CH", "la «ch» de «cheese»"),
        ("D", "la «d» de «dog»"),
        ("DH", "la «th» sonora de «this» (lengua entre los dientes)"),
        ("F", "la «f» de «fun»"),
        ("G", "la «g» de «go»"),
        ("HH", "la «h» aspirada de «hat» (solo aire)"),
        ("JH", "la «j» de «jump»"),
        ("K", "la «c» de «key»"),
        ("L", "la «l» de «leg»"),
        ("M", "la «m» de «mom»"),
        ("N", "la «n» de «no»"),
        ("NG", "la «ng» nasal de «sing»"),
        ("P", "la «p» de «pin»"),
        ("R", "la «r» sin vibrar de «red»"),
        ("S", "la «s» de «sun»"),
        ("SH", "la «sh» de «she»"),
        ("T", "la «t» de «ten»"),
        ("TH", "la «th» sorda de «think» (lengua entre los dientes)"),
        ("V", "la «v» de «van» (diente sobre labio)"),
        ("W", "la «w» de «we» (labios redondos)"),
        ("Y", "la «y» de «yes»"),
        ("Z", "la «z» de «zoo» (con vibración)"),
    ];
    NAMES
        .iter()
        .find(|(p, _)| *p == base(phone))
        .map(|(_, n)| n.to_string())
        .unwrap_or_else(|| base(phone).to_string())
}

/// Consejo articular en español para un fonema (plantilla determinista,
/// sin LLM: rápido y offline, como pide el plan §5.5).
pub fn tip(phone: &str) -> Option<&'static str> {
    const TIPS: &[(&str, &str)] = &[
        (
            "TH",
            "Pon la punta de la lengua entre los dientes de arriba y sopla sin voz (think, thumb)",
        ),
        (
            "DH",
            "Igual que TH pero con voz: la lengua asoma entre los dientes (this, that)",
        ),
        (
            "SH",
            "Redondea los labios y sopla suave, sin la «t» inicial de CH (she)",
        ),
        (
            "CH",
            "Empieza como T y suelta aire: la «ch» de «chat» (chat, cheese)",
        ),
        (
            "V",
            "Dientes de arriba sobre el labio de abajo, con voz; no cierres los labios como en B (very)",
        ),
        (
            "B",
            "Cierra y abre los labios; si esperabas V, los dientes de arriba tocan el labio de abajo",
        ),
        (
            "W",
            "Labios muy redondeados, como para silbar; no toques los dientes (we)",
        ),
        (
            "H",
            "Sopla aire suave, como empañando un cristal; no lo omitas (house)",
        ),
        (
            "IH",
            "La «i» corta y relajada de «ship»; más corta que la «i» larga de «sheep»",
        ),
        (
            "IY",
            "La «i» larga, estirando la boca como al sonreír (sheep)",
        ),
        (
            "AE",
            "Abre mucho la boca, entre la «a» y la «e» (cat)",
        ),
        (
            "EH",
            "Boca semiabierta, como la «e» corta de «bet»",
        ),
        (
            "NG",
            "El nasal de «sing»: el aire sale por la nariz, sin cerrar los labios",
        ),
        (
            "N",
            "Lengua en el paladar y aire por la nariz; NG se queda más atrás, en la nariz",
        ),
        (
            "R",
            "Riza la lengua hacia atrás sin tocar el paladar; no la vibras como la «rr»",
        ),
        (
            "ER",
            "Vocal con la lengua rizada hacia atrás (bird, water)",
        ),
        (
            "AH",
            "Vocal neutra y corta, como la «a» débil de «about»",
        ),
        (
            "L",
            "Punta de la lengua contra el paladar, detrás de los dientes (light); la «ll» española es más dura",
        ),
    ];
    TIPS
        .iter()
        .find(|(p, _)| *p == base(phone))
        .map(|(_, t)| *t)
}

/// Consejo para cuando se inserta una vocal de más (epenthesis): el error
/// típico de añadir vocalfinal a grupos consonánticos (PLAN §5.3).
pub fn epenthesis_tip() -> &'static str {
    "No añadas una vocal al final del grupo de consonantes: termina el sonido seco"
}

/// Consejo genérico para una sustitución fuera de la tabla: en palabras
/// claras, con nombres amigables de los sonidos (quien no lee IPA debe
/// entender qué cambiar).
pub fn compare_tip(expected: &str, heard: &str) -> String {
    format!(
        "Dijiste {} en vez de {}. Escucha la palabra modelo y repítela despacio imitando la boca",
        sound_name(heard),
        sound_name(expected)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quita_el_estres() {
        assert_eq!(base("AH0"), "AH");
        assert_eq!(base("OW1"), "OW");
        assert_eq!(base("TH"), "TH");
    }

    #[test]
    fn pasa_a_ipa_con_estres() {
        assert_eq!(ipa("HH"), "h");
        assert_eq!(ipa("OW1"), "ˈoʊ");
        assert_eq!(word_ipa(&["HH".into(), "AH0".into(), "L".into(), "OW1".into()]), "hʌlˈoʊ");
    }

    #[test]
    fn detecta_confusiones_tipicas() {
        assert!(is_typical("TH", "S")); // think -> sink
        assert!(is_typical("S", "TH")); // sin importar el orden
        assert!(is_typical("NG", "N")); // sing -> sin
        assert!(is_typical("IH", "IY")); // ship <-> sheep
        assert!(!is_typical("TH", "TH")); // igual no es confusión
        assert!(!is_typical("K", "S")); // fuera de la tabla
    }

    #[test]
    fn detecta_fonemas_relacionados() {
        assert!(is_related("B", "P")); // sonoro/sordo
        assert!(is_related("M", "NG")); // nasales
        assert!(is_related("AE", "EH")); // vocales cercanas
        assert!(!is_related("K", "S")); // sin relación cercana
    }

    #[test]
    fn reconoce_vocales() {
        assert!(is_vowel("AH0"));
        assert!(is_vowel("IY"));
        assert!(!is_vowel("TH"));
        assert!(!is_vowel("NG"));
    }

    #[test]
    fn todos_los_fonemas_del_diccionario_tienen_ipa() {
        // Si ARPAbet cambia o falta un fonema en la tabla, esto lo dice
        for phone in ["AA", "AE", "AH", "AO", "AW", "AY", "EH", "ER", "EY", "IH", "IY", "OW", "OY", "UH", "UW",
                      "B", "CH", "D", "DH", "F", "G", "HH", "JH", "K", "L", "M", "N", "NG", "P", "R",
                      "S", "SH", "T", "TH", "V", "W", "Y", "Z"] {
            assert_ne!(ipa(phone), "?", "falta el IPA de {phone}");
        }
    }

    #[test]
    fn los_fonemas_tipicos_tienen_consejo() {
        for phone in ["TH", "DH", "SH", "CH", "V", "B", "W", "H", "IH", "IY", "AE", "EH", "NG", "N", "R", "ER", "AH"] {
            assert!(tip(phone).is_some(), "falta consejo para {phone}");
        }
    }

    #[test]
    fn todos_los_fonemas_tienen_nombre_amigable() {
        // Si falta uno, el fallback devuelve el código crudo y se nota
        for phone in ["AA", "AE", "AH", "AO", "AW", "AY", "EH", "ER", "EY", "IH", "IY", "OW", "OY", "UH", "UW",
                      "B", "CH", "D", "DH", "F", "G", "HH", "JH", "K", "L", "M", "N", "NG", "P", "R",
                      "S", "SH", "T", "TH", "V", "W", "Y", "Z"] {
            assert_ne!(sound_name(phone), phone, "falta el nombre amigable de {phone}");
        }
        // Con estrés no cambia el nombre
        assert_eq!(sound_name("TH0"), sound_name("TH"));
    }

    #[test]
    fn el_consejo_generico_es_explicito_sin_simbolos() {
        // Quien no lee IPA debe entender qué dijo y qué se esperaba
        let tip = compare_tip("TH", "S");
        assert!(tip.contains("think"), "{tip}");
        assert!(tip.contains("sun"), "{tip}");
        // Ningún símbolo IPA suelto en el consejo
        assert!(!tip.contains('θ') && !tip.contains('ʃ') && !tip.contains('ð'), "quedó algún IPA: {tip}");
    }
}