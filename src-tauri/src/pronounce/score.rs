//! Scoring fonético (Fase 1, docs/PLAN.md §5).
//!
//! Pipeline: palabras -> fonemas CMU -> distancia de edición ponderada con
//! la matriz de confusiones típicas es->en -> score 0-100 + veredicto +
//! como máximo 2 correcciones (más frustra, §5.5).
//!
//! Fase 1 mide la pronunciación segmental (los fonemas); NO mide entonación
//! ni ritmo (eso llega en Fase 2/3, §5.6).

use serde::Serialize;

use super::{dict, phones};

// Costos de la distancia de edición sobre fonemas. Los valores son
// iniciales: se calibran con el golden set del plan §5.7.
/// Sustitución dentro de la matriz de confusiones es->en: se comenta con
/// consejo didáctico y pesa un poco menos que una arbitraria.
const SUB_TYPICAL: f64 = 0.7;
/// Misma clase articulatoria (sonoro/sordo, nasal, vocal cercana).
const SUB_RELATED: f64 = 0.85;
/// Sustitución fuera de toda tabla.
const SUB_OTHER: f64 = 1.0;
/// Fonema omitido.
const DEL_COST: f64 = 0.85;
/// Omitir H o R: muy común en hispanohablantes y menos grave.
const DEL_MINOR: f64 = 0.55;
/// Consonante insertada de más.
const INS_COST: f64 = 0.85;
/// Vocal insertada al final de un grupo (epenthesis): error típico menor.
const INS_MINOR: f64 = 0.55;
/// Palabra que falta o sobra en una frase.
const WORD_GAP: f64 = 0.75;

/// Cuantificación del resultado, con sus umbrales del plan §5.4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    /// ≥ 85: sigue, no interrumpe
    Correct,
    /// 65-84: "casi… ¿probamos otra vez?"
    Close,
    /// 40-64: repite con consejo fonético concreto
    Review,
    /// < 40: descompón en sonidos y modela la pronunciación
    Wrong,
}

/// Tipo de problema encontrado al comparar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueKind {
    /// Se dijo un fonema distinto al esperado
    Substituted,
    /// Falta un fonema esperado
    Missing,
    /// Sobra un fonema
    Extra,
    /// Lo oído no está en el diccionario: no se pudo fonemizar
    NotRecognized,
}

impl IssueKind {
    /// Orden de prioridad para mostrar los problemas.
    fn rank(self) -> u8 {
        match self {
            IssueKind::NotRecognized => 0,
            IssueKind::Substituted => 1,
            IssueKind::Missing => 2,
            IssueKind::Extra => 3,
        }
    }
}

/// Un problema concreto entre lo esperado y lo oído.
#[derive(Debug, Clone, Serialize)]
pub struct PhonemeIssue {
    /// Fonema esperado en ARPAbet (o la palabra entera si NotRecognized)
    pub expected: String,
    /// Fonema esperado en IPA, para mostrar (§5.2: la UI muestra IPA)
    pub expected_display: String,
    /// Nombre amigable del fonema esperado («la «th» de «think»»), para
    /// quien no lee IPA; None en los problemas a nivel de palabra
    pub expected_sound: Option<String>,
    /// Fonema oído, si lo hubo
    pub heard: Option<String>,
    /// Fonema oído en IPA
    pub heard_display: Option<String>,
    /// Nombre amigable del fonema oído
    pub heard_sound: Option<String>,
    pub kind: IssueKind,
    /// Consejo articular en español (plantilla determinista, offline)
    pub tip: Option<String>,
    /// ¿Es una confusión típica de hispanohablantes?
    pub typical: bool,
}

/// Cómo salió una palabra del ejercicio.
#[derive(Debug, Clone, Serialize)]
pub struct WordScore {
    pub expected: String,
    pub heard: String,
    /// 0..100
    pub score: u32,
    pub expected_ipa: String,
    pub heard_ipa: String,
    /// ¿Lo oído estaba en el diccionario fonético?
    pub heard_in_dict: bool,
}

/// Resultado completo de puntuar una palabra o frase.
#[derive(Debug, Clone, Serialize)]
pub struct PronunciationScore {
    pub target: String,
    pub heard: String,
    /// 0..100
    pub score: u32,
    pub verdict: Verdict,
    /// Una entrada por palabra alineada (en orden)
    pub words: Vec<WordScore>,
    /// Como máximo 2 cosas que corregir (§5.5)
    pub issues: Vec<PhonemeIssue>,
}

/// Operación de la alineación fonema a fonema.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    Equal,
    /// (índice en esperado, índice en oído)
    Sub(usize, usize),
    /// Fonema del esperado que no se oyó
    Del(usize),
    /// Fonema del oído que sobra
    Ins(usize),
}

/// Comparación de una palabra objetivo con la oída (mejor variante).
struct Comparison {
    /// Lo oído no está en el diccionario: no se puede fonemizar
    oov: bool,
    /// Fonemas de la mejor variante de cada lado
    exp: Vec<String>,
    heard: Vec<String>,
    /// Distancia normalizada 0..1 (cruda / longitud máxima)
    dist: f64,
    ops: Vec<Op>,
}

fn sub_cost(expected: &str, heard: &str) -> f64 {
    if expected == heard {
        0.0
    } else if phones::is_typical(expected, heard) {
        SUB_TYPICAL
    } else if phones::is_related(expected, heard) {
        SUB_RELATED
    } else {
        SUB_OTHER
    }
}

fn del_cost(phone: &str) -> f64 {
    match phones::base(phone) {
        "HH" | "R" => DEL_MINOR,
        _ => DEL_COST,
    }
}

fn ins_cost(phone: &str) -> f64 {
    if phones::is_vowel(phone) {
        INS_MINOR
    } else {
        INS_COST
    }
}

/// Distancia de edición ponderada entre dos secuencias de fonemas, con
/// backtrace para saber QUÉ se sustituyó/omitió/insertó.
fn align_phones(exp: &[String], heard: &[String]) -> (f64, Vec<Op>) {
    let n = exp.len();
    let m = heard.len();
    let mut d = vec![vec![0.0f64; m + 1]; n + 1];

    for i in 1..=n {
        d[i][0] = d[i - 1][0] + del_cost(&exp[i - 1]);
    }
    for j in 1..=m {
        d[0][j] = d[0][j - 1] + ins_cost(&heard[j - 1]);
    }
    for i in 1..=n {
        for j in 1..=m {
            let sub = d[i - 1][j - 1] + sub_cost(&exp[i - 1], &heard[j - 1]);
            let del = d[i - 1][j] + del_cost(&exp[i - 1]);
            let ins = d[i][j - 1] + ins_cost(&heard[j - 1]);
            d[i][j] = sub.min(del).min(ins);
        }
    }

    // Backtrace: reconstruye las operaciones eligiendo el camino óptimo
    let mut ops = Vec::new();
    let (mut i, mut j) = (n, m);
    while i > 0 || j > 0 {
        if i > 0 && j > 0 {
            let cost = sub_cost(&exp[i - 1], &heard[j - 1]);
            if (d[i][j] - d[i - 1][j - 1] - cost).abs() < 1e-9 {
                ops.push(if exp[i - 1] == heard[j - 1] {
                    Op::Equal
                } else {
                    Op::Sub(i - 1, j - 1)
                });
                i -= 1;
                j -= 1;
                continue;
            }
        }
        if i > 0 && (d[i][j] - d[i - 1][j] - del_cost(&exp[i - 1])).abs() < 1e-9 {
            ops.push(Op::Del(i - 1));
            i -= 1;
            continue;
        }
        ops.push(Op::Ins(j - 1));
        j -= 1;
    }
    ops.reverse();

    (d[n][m], ops)
}

/// Compara una palabra objetivo con la oída eligiendo la mejor variante
/// de pronunciación de cada lado.
fn compare(exp_variants: &[Vec<String>], heard_variants: &[Vec<String>]) -> Comparison {
    let mut best: Option<Comparison> = None;
    for exp in exp_variants {
        for heard in heard_variants {
            let (dist, ops) = align_phones(exp, heard);
            let max_len = exp.len().max(heard.len()).max(1) as f64;
            let cand = Comparison {
                oov: false,
                exp: exp.clone(),
                heard: heard.clone(),
                dist: dist / max_len,
                ops,
            };
            let better = match best.as_ref() {
                Some(b) => cand.dist < b.dist,
                None => true,
            };
            if better {
                best = Some(cand);
            }
        }
    }
    best.unwrap_or(Comparison {
        oov: true,
        exp: Vec::new(),
        heard: Vec::new(),
        dist: 1.0,
        ops: Vec::new(),
    })
}

/// Paso de la alineación palabra a palabra (DTW ligero del plan §5.1).
enum Step {
    /// (índice objetivo, índice oído, comparación fonética)
    Match(usize, usize, Comparison),
    /// Palabra objetivo que no se dijo
    Missing(usize),
    /// Palabra oída que sobra
    Extra(usize),
}

/// Alinea las palabras objetivo con las oídas (Levenshtein ponderado).
// La matriz de programación dinámica se recorre por índices a propósito:
// cada celda necesita sus tres vecinas (i-1,j-1), (i-1,j) e (i,j-1).
#[allow(clippy::needless_range_loop)]
fn align_words(
    target: &[String],
    heard: &[String],
    heard_variants: &[Vec<Vec<String>>],
) -> Vec<Step> {
    let n = target.len();
    let m = heard.len();

    let word_cost = |ti: usize, hi: usize| -> f64 {
        if dict::normalize(&target[ti]) == heard[hi] {
            return 0.0;
        }
        if heard_variants[hi].is_empty() {
            // Lo oído no se puede fonemizar: máximo desacuerdo
            return 1.0;
        }
        compare(&dict::variants(&target[ti]), &heard_variants[hi]).dist
    };

    let mut d = vec![vec![0.0f64; m + 1]; n + 1];
    for i in 1..=n {
        d[i][0] = i as f64 * WORD_GAP;
    }
    for j in 1..=m {
        d[0][j] = j as f64 * WORD_GAP;
    }
    for i in 1..=n {
        for j in 1..=m {
            let sub = d[i - 1][j - 1] + word_cost(i - 1, j - 1);
            let del = d[i - 1][j] + WORD_GAP;
            let ins = d[i][j - 1] + WORD_GAP;
            d[i][j] = sub.min(del).min(ins);
        }
    }

    let mut steps = Vec::new();
    let (mut i, mut j) = (n, m);
    while i > 0 || j > 0 {
        if i > 0 && j > 0 {
            let cost = word_cost(i - 1, j - 1);
            if (d[i][j] - d[i - 1][j - 1] - cost).abs() < 1e-9 {
                let comparison = compare(&dict::variants(&target[i - 1]), &heard_variants[j - 1]);
                steps.push(Step::Match(i - 1, j - 1, comparison));
                i -= 1;
                j -= 1;
                continue;
            }
        }
        if i > 0 && (d[i][j] - d[i - 1][j] - WORD_GAP).abs() < 1e-9 {
            steps.push(Step::Missing(i - 1));
            i -= 1;
            continue;
        }
        steps.push(Step::Extra(j - 1));
        j -= 1;
    }
    steps.reverse();
    steps
}

/// Problemas que genera la comparación fonética de una palabra alineada
/// (solo se llama con comparaciones ya fonemizadas).
fn issues_for(step: &Step) -> Vec<PhonemeIssue> {
    let Step::Match(_, _, comparison) = step else {
        return Vec::new();
    };
    comparison
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Equal => None,
            Op::Sub(ei, hi) => {
                let (e, h) = (&comparison.exp[*ei], &comparison.heard[*hi]);
                Some(PhonemeIssue {
                    expected: e.clone(),
                    expected_display: phones::ipa(e),
                    expected_sound: Some(phones::sound_name(e)),
                    heard: Some(h.clone()),
                    heard_display: Some(phones::ipa(h)),
                    heard_sound: Some(phones::sound_name(h)),
                    kind: IssueKind::Substituted,
                    tip: phones::tip(e)
                        .map(str::to_string)
                        .or_else(|| Some(phones::compare_tip(e, h))),
                    typical: phones::is_typical(e, h),
                })
            }
            Op::Del(ei) => {
                let e = &comparison.exp[*ei];
                Some(PhonemeIssue {
                    expected: e.clone(),
                    expected_display: phones::ipa(e),
                    expected_sound: Some(phones::sound_name(e)),
                    heard: None,
                    heard_display: None,
                    heard_sound: None,
                    kind: IssueKind::Missing,
                    tip: phones::tip(e)
                        .map(str::to_string)
                        .or_else(|| Some("No se escuchó este sonido; pronúncialo completo".to_string())),
                    typical: false,
                })
            }
            Op::Ins(hi) => {
                let h = &comparison.heard[*hi];
                Some(PhonemeIssue {
                    expected: String::new(),
                    expected_display: String::new(),
                    expected_sound: None,
                    heard: Some(h.clone()),
                    heard_display: Some(phones::ipa(h)),
                    heard_sound: Some(phones::sound_name(h)),
                    kind: IssueKind::Extra,
                    tip: if phones::is_vowel(h) {
                        Some(phones::epenthesis_tip().to_string())
                    } else {
                        Some(format!("Sobró {} — repítelo sin ese sonido extra", phones::sound_name(h)))
                    },
                    typical: false,
                })
            }
        })
        .collect()
}

/// Palabra objetivo -> variantes; error amable si no está en el diccionario.
fn target_variants(word: &str) -> Result<Vec<Vec<String>>, String> {
    let variants = dict::variants(word);
    if variants.is_empty() {
        return Err(format!(
            "«{word}» no está en el diccionario fonético; prueba con otra palabra"
        ));
    }
    Ok(variants)
}

/// Divide un texto en palabras normalizadas (sin puntuación, en minúsculas).
fn words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(dict::normalize)
        .filter(|w| !w.is_empty())
        .collect()
}

/// Puntúa la pronunciación: compara la palabra/frase objetivo con lo que
/// se reconoció en el audio. `target` y `heard` son texto (la transcripción
/// la produce el motor whisper por su cuenta).
pub fn score(target: &str, heard: &str) -> Result<PronunciationScore, String> {
    let target_words = words(target);
    let heard_words = words(heard);

    if target_words.is_empty() {
        return Err("Escribe la palabra o frase que quieres practicar".to_string());
    }
    if heard_words.is_empty() {
        return Err("No oí tu voz; graba de nuevo y pronuncia la palabra completa".to_string());
    }

    // La objetivo debe existir en el diccionario (si no, no hay con qué comparar)
    for word in &target_words {
        target_variants(word)?;
    }
    let heard_variants: Vec<Vec<Vec<String>>> =
        heard_words.iter().map(|w| dict::variants(w)).collect();

    let steps = align_words(&target_words, &heard_words, &heard_variants);

    // Costo total y desglose por palabra
    let mut total_cost = 0.0;
    let mut word_scores = Vec::new();
    let mut all_issues = Vec::new();

    for step in &steps {
        match step {
            Step::Match(ti, hi, comparison) => {
                total_cost += comparison.dist;
                let score = (100.0 * (1.0 - comparison.dist)).round().clamp(0.0, 100.0) as u32;
                word_scores.push(WordScore {
                    expected: target_words[*ti].clone(),
                    heard: heard_words[*hi].clone(),
                    score,
                    expected_ipa: phones::word_ipa(&dict::variants(&target_words[*ti])[0]),
                    heard_ipa: if comparison.oov {
                        String::new()
                    } else {
                        phones::word_ipa(&comparison.heard)
                    },
                    heard_in_dict: !comparison.oov,
                });
                if comparison.oov {
                    // Lo oído no se pudo fonemizar: se señala la palabra entera
                    let expected = &target_words[*ti];
                    all_issues.push(PhonemeIssue {
                        expected: expected.clone(),
                        expected_display: phones::word_ipa(&dict::variants(expected)[0]),
                        expected_sound: None,
                        heard: Some(heard_words[*hi].clone()),
                        heard_display: None,
                        heard_sound: None,
                        kind: IssueKind::NotRecognized,
                        tip: Some(format!(
                            "No reconocí «{}» al comparar; pronuncia «{expected}» más despacio y separando sonidos",
                            heard_words[*hi]
                        )),
                        typical: false,
                    });
                } else {
                    all_issues.extend(issues_for(step));
                }
            }
            Step::Missing(ti) => {
                total_cost += WORD_GAP;
                let expected = &target_words[*ti];
                word_scores.push(WordScore {
                    expected: expected.clone(),
                    heard: String::new(),
                    score: 0,
                    expected_ipa: phones::word_ipa(&dict::variants(expected)[0]),
                    heard_ipa: String::new(),
                    heard_in_dict: false,
                });
                all_issues.push(PhonemeIssue {
                    expected: expected.clone(),
                    expected_display: phones::word_ipa(&dict::variants(expected)[0]),
                    expected_sound: None,
                    heard: None,
                    heard_display: None,
                    heard_sound: None,
                    kind: IssueKind::Missing,
                    tip: Some(format!("No se escuchó «{expected}»; pronuncia la palabra completa")),
                    typical: false,
                });
            }
            Step::Extra(hi) => {
                total_cost += WORD_GAP;
                let h = &heard_words[*hi];
                // La palabra extra puede no estar en el diccionario
                let extra_variants = dict::variants(h);
                word_scores.push(WordScore {
                    expected: String::new(),
                    heard: h.clone(),
                    score: 0,
                    expected_ipa: String::new(),
                    heard_ipa: extra_variants
                        .first()
                        .map(|v| phones::word_ipa(v))
                        .unwrap_or_default(),
                    heard_in_dict: !extra_variants.is_empty(),
                });
                all_issues.push(PhonemeIssue {
                    expected: String::new(),
                    expected_display: String::new(),
                    expected_sound: None,
                    heard: Some(h.clone()),
                    heard_display: None,
                    heard_sound: None,
                    kind: IssueKind::Extra,
                    tip: Some(format!("Sobró la palabra «{h}»")),
                    typical: false,
                });
            }
        }
    }

    // Score global: costo total contra el mayor número de palabras
    let n = target_words.len().max(heard_words.len()) as f64;
    let score = (100.0 * (1.0 - total_cost / n)).round().clamp(0.0, 100.0) as u32;

    // Como máximo 2 correcciones (§5.5): primero las típicas es->en,
    // luego por tipo y por orden en la frase
    all_issues.sort_by(|a, b| {
        b.typical
            .cmp(&a.typical)
            .then(a.kind.rank().cmp(&b.kind.rank()))
    });
    all_issues.truncate(2);

    Ok(PronunciationScore {
        target: target.to_string(),
        heard: heard.to_string(),
        score,
        verdict: verdict(score),
        words: word_scores,
        issues: all_issues,
    })
}

/// Umbrales del plan §5.4 (iniciales: se calibran con datos reales, §5.7).
pub fn verdict(score: u32) -> Verdict {
    match score {
        85..=100 => Verdict::Correct,
        65..=84 => Verdict::Close,
        40..=64 => Verdict::Review,
        _ => Verdict::Wrong,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palabra_perfecta_sale_cien() {
        let result = score("hello", "hello").unwrap();
        assert_eq!(result.score, 100);
        assert_eq!(result.verdict, Verdict::Correct);
        assert!(result.issues.is_empty());
        assert_eq!(result.words.len(), 1);
        assert_eq!(result.words[0].expected_ipa, "hʌlˈoʊ");
    }

    #[test]
    fn ignora_mayusculas_y_puntuacion() {
        let result = score("Hello.", "HELLO!").unwrap();
        assert_eq!(result.score, 100);
        assert_eq!(result.verdict, Verdict::Correct);
    }

    #[test]
    fn think_vs_sink_detecta_la_confusion_tipica() {
        // El ejemplo del plan §5.3: /θ/ -> /s/
        let result = score("think", "sink").unwrap();
        assert!(result.score < 85, "un error fonético típico no puede ser 'correct': {}", result.score);
        assert!(result.score >= 65);
        assert_eq!(result.verdict, Verdict::Close);

        let issue = result.issues.first().expect("debe señalar el fonema");
        assert_eq!(issue.expected, "TH");
        assert_eq!(issue.heard.as_deref(), Some("S"));
        assert!(issue.typical);
        assert!(issue.tip.is_some());
        // La UI muestra IPA, no ARPAbet (§5.2)
        assert_eq!(issue.expected_display, "θ");
        assert_eq!(issue.heard_display.as_deref(), Some("s"));
        // Y también el nombre amigable con palabra de ejemplo: quien no
        // lee IPA entiende qué dijo y qué se esperaba
        assert_eq!(
            issue.expected_sound.as_deref(),
            Some("la «th» sorda de «think» (lengua entre los dientes)")
        );
        assert_eq!(issue.heard_sound.as_deref(), Some("la «s» de «sun»"));
    }

    #[test]
    fn ship_vs_sheep_no_distingue_largo_corto() {
        // /ɪ/ vs /iː/: el plan lo marca como confusión típica
        let result = score("ship", "sheep").unwrap();
        assert!(result.score < 85);
        let issue = result.issues.first().expect("debe señalar el fonema");
        assert!(issue.typical);
        // El fonema se reporta en ARPAbet completo (con cifra de estrés)
        assert_eq!(issue.expected, "IH1");
        assert_eq!(issue.heard.as_deref(), Some("IY1"));
    }

    #[test]
    fn sing_vs_sin_sena_la_nasal() {
        let result = score("sing", "sin").unwrap();
        assert!(result.score < 85);
        let issue = result.issues.first().expect("debe señalar el fonema");
        // NG->N sale como sustitución típica (cuesta menos que omitir+insertar)
        assert_eq!(issue.kind, IssueKind::Substituted);
        assert_eq!(issue.expected, "NG");
        assert_eq!(issue.heard.as_deref(), Some("N"));
        assert!(issue.typical);
    }

    #[test]
    fn palabra_completamente_distinta_es_wrong() {
        let result = score("cat", "dog").unwrap();
        assert_eq!(result.verdict, Verdict::Wrong);
        assert!(result.score < 40);
    }

    #[test]
    fn palabra_objetivo_fuera_del_diccionario_es_error() {
        let error = score("zzxyqww", "hello").unwrap_err();
        assert!(error.contains("diccionario fonético"), "error: {error}");
    }

    #[test]
    fn sin_texto_objetivo_o_sin_voz_es_error() {
        assert!(score("", "hello").is_err());
        assert!(score("hello", "   ").is_err());
    }

    #[test]
    fn lo_oido_fuera_del_diccionario_se_senal() {
        // "blorpo" no existe en el CMU: no se puede fonemizar
        let result = score("think", "blorpo").unwrap();
        assert_eq!(result.verdict, Verdict::Wrong);
        let issue = result.issues.first().expect("debe señalar el problema");
        assert_eq!(issue.kind, IssueKind::NotRecognized);
        assert!(!result.words[0].heard_in_dict);
    }

    #[test]
    fn frase_con_palabra_perdida_baja_el_score() {
        let result = score("hello world", "hello").unwrap();
        assert_eq!(result.verdict, Verdict::Review);
        assert_eq!(result.words.len(), 2);
        assert_eq!(result.words[1].expected, "world");
        assert_eq!(result.words[1].score, 0);
        assert!(result.issues.iter().any(|i| i.expected == "world" && i.kind == IssueKind::Missing));
    }

    #[test]
    fn frase_con_palabra_sobra() {
        let result = score("hello", "hello there").unwrap();
        assert!(result.words.iter().any(|w| w.heard == "there" && w.expected.is_empty()));
        assert!(result.score < 100);
    }

    #[test]
    fn nunca_corrige_mas_de_dos_cosas() {
        // Varias palabras con errores a la vez: el plan §5.5 pide tope de 2
        let result = score("think about it", "sink about eat").unwrap();
        assert!(result.issues.len() <= 2, "issues: {}", result.issues.len());
    }

    #[test]
    fn epenthesis_pesa_menos_que_una_consonante_insertada() {
        // Insertar vocal al final (típico) cuesta menos que una consonante
        assert!(ins_cost("AH0") < ins_cost("S"));
        // Omitir H o R es menor que omitir otros fonemas
        assert!(del_cost("HH") < del_cost("K"));
        assert!(del_cost("R") < del_cost("K"));
    }

    #[test]
    fn costos_de_sustitucion_ordenados() {
        // típica < relacionada < arbitraria
        assert!(sub_cost("TH", "S") < sub_cost("B", "P"));
        assert!(sub_cost("B", "P") < sub_cost("K", "S"));
        // igual cuesta cero
        assert_eq!(sub_cost("K", "K"), 0.0);
    }

    #[test]
    fn umbrales_del_veredicto() {
        assert_eq!(verdict(85), Verdict::Correct);
        assert_eq!(verdict(84), Verdict::Close);
        assert_eq!(verdict(65), Verdict::Close);
        assert_eq!(verdict(64), Verdict::Review);
        assert_eq!(verdict(40), Verdict::Review);
        assert_eq!(verdict(39), Verdict::Wrong);
    }

    #[test]
    fn homofonas_con_distinta_ortografia_pasan() {
        // "write"/"right" suenan igual: el score fonético no debe penalizar
        let result = score("write", "right").unwrap();
        assert_eq!(result.score, 100);
    }
}