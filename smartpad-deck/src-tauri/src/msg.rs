//! Messages destinés à l'utilisateur, sous forme de **codes** et non de phrases.
//!
//! Le backend ne connaît aucune langue : il renvoie un identifiant (`code`) et
//! ses paramètres, que le frontend traduit via son catalogue unique
//! (`src/locales/`). Cela évite d'entretenir deux systèmes de traduction.
//!
//! Les messages d'erreur techniques (COM, midir, enigo) n'ont pas de code : ils
//! passent par [`Msg::raw`], et le frontend les affiche tels quels.

/// Un message traduisible : une clé de catalogue et ses paramètres positionnels,
/// substitués côté frontend aux marqueurs `{0}`, `{1}`…
#[derive(Clone, Debug, serde::Serialize)]
pub struct Msg {
    /// Clé du catalogue, ex. `"result.volume_pct"`.
    pub code: String,
    /// Paramètres positionnels, dans l'ordre.
    pub params: Vec<String>,
}

impl Msg {
    /// Message sans paramètre.
    pub fn new(code: &str) -> Self {
        Msg {
            code: code.to_string(),
            params: Vec::new(),
        }
    }

    /// Message avec paramètres.
    pub fn with(code: &str, params: Vec<String>) -> Self {
        Msg {
            code: code.to_string(),
            params,
        }
    }

    /// Message déjà rédigé, non traduisible : erreur système remontée telle
    /// quelle. Le frontend ne trouvera pas la clé dans son catalogue et
    /// affichera donc le texte lui-même — comportement voulu.
    pub fn raw(text: impl Into<String>) -> Self {
        Msg {
            code: text.into(),
            params: Vec::new(),
        }
    }
}
