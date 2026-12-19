//! Every text the app shows, in Spanish (rioplatense) and English, side by
//! side. No other file writes words for the screen: they ask here.
//!
//! - `t(T::Save)`                        a plain text
//! - `tf(T::SavedTo, &[("path", &p)])`   a text with values in `{name}`
//! - `tn(P::Outlines, 2)`                singular or plural, with `{n}`
//! - `Msg`                               a message that is kept (status bar,
//!                                       results) and follows the language
//!
//! The content of projects (names of fonts, masters, instances) and the
//! person's own scripts are never translated.

use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::fmt::Display;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Es,
    En,
}

/// What the person picked in Settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum LangChoice {
    #[default]
    Auto,
    Es,
    En,
}

impl LangChoice {
    pub fn resolve(self, system: Lang) -> Lang {
        match self {
            LangChoice::Auto => system,
            LangChoice::Es => Lang::Es,
            LangChoice::En => Lang::En,
        }
    }
}

thread_local! {
    // the whole interface is drawn from one thread
    static LANG: Cell<Lang> = const { Cell::new(Lang::Es) };
}

pub fn set(lang: Lang) {
    LANG.with(|l| l.set(lang));
}

pub fn lang() -> Lang {
    LANG.with(|l| l.get())
}

/// Spanish when the computer is in Spanish, English for anything else.
pub fn from_tag(tag: &str) -> Lang {
    let tag = tag.to_ascii_lowercase();
    if tag == "es" || tag.starts_with("es-") || tag.starts_with("es_") {
        Lang::Es
    } else {
        Lang::En
    }
}

#[cfg(target_os = "macos")]
pub fn system_lang() -> Lang {
    // the first of the languages in System Settings > Language & Region
    // only reads the person's list
    let first = unsafe { objc2_foundation::NSLocale::preferredLanguages().firstObject() };
    from_tag(&first.map(|s| s.to_string()).unwrap_or_default())
}

#[cfg(not(target_os = "macos"))]
pub fn system_lang() -> Lang {
    let tag = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|v| std::env::var(v).ok()).find(|v| !v.is_empty());
    from_tag(&tag.unwrap_or_default())
}

fn pick(pair: (&'static str, &'static str), lang: Lang) -> &'static str {
    match lang {
        Lang::Es => pair.0,
        Lang::En => pair.1,
    }
}

/// Replace each `{name}` found in `args`; any other brace stays as written.
fn fill(template: &str, args: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        rest = &rest[open..];
        let found = rest.find('}').and_then(|close| args.iter().find(|a| a.0 == &rest[1..close]).map(|a| (close, a.1)));
        match found {
            Some((close, value)) => {
                out.push_str(&value.to_string());
                rest = &rest[close + 1..];
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn t(key: T) -> &'static str {
    pick(key.pair(), lang())
}

/// The same text in a given language, whatever the interface is using.
pub fn t_in(key: T, lang: Lang) -> &'static str {
    pick(key.pair(), lang)
}

pub fn tf(key: T, args: &[(&str, &dyn Display)]) -> String {
    fill(t(key), args)
}

/// The text in capitals with `{name}` put in afterwards, so the name keeps its case
/// (the glyphs "a" and "A" are different ones).
pub fn upper_with_name(key: T, name: &str) -> String {
    t(key).to_uppercase().replace("{NAME}", name)
}

pub fn tn(key: P, n: usize) -> String {
    tnf(key, n, &[])
}

pub fn tnf(key: P, n: usize, args: &[(&str, &dyn Display)]) -> String {
    let (one, many) = key.forms();
    let template = pick(if n == 1 { one } else { many }, lang());
    let mut all: Vec<(&str, &dyn Display)> = vec![("n", &n)];
    all.extend_from_slice(args);
    fill(template, &all)
}

/// A message kept around: it is put into words each time it is shown.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Msg {
    /// Not ours to translate: names, paths, what the system or a script says.
    Raw(String),
    Text(T, Vec<(&'static str, Msg)>),
    Count(P, usize, Vec<(&'static str, Msg)>),
    Lines(Vec<Msg>),
}

impl Msg {
    pub fn raw(s: impl Display) -> Msg {
        Msg::Raw(s.to_string())
    }

    pub fn render(&self) -> String {
        fn with<R>(args: &[(&'static str, Msg)], f: impl FnOnce(&[(&str, &dyn Display)]) -> R) -> R {
            let args: Vec<(&str, &dyn Display)> = args.iter().map(|(k, v)| (*k, v as &dyn Display)).collect();
            f(&args)
        }
        match self {
            Msg::Raw(s) => s.clone(),
            Msg::Text(key, args) => with(args, |a| tf(*key, a)),
            Msg::Count(key, n, args) => with(args, |a| tnf(*key, *n, a)),
            Msg::Lines(lines) => lines.iter().map(Msg::render).collect::<Vec<_>>().join("\n"),
        }
    }
}

impl Display for Msg {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.render())
    }
}

impl Default for Msg {
    fn default() -> Self {
        Msg::Raw(String::new())
    }
}

impl From<T> for Msg {
    fn from(key: T) -> Msg {
        Msg::Text(key, vec![])
    }
}

macro_rules! texts {
    ($($name:ident: $es:expr, $en:expr;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
        pub enum T { $($name),* }
        impl T {
            #[cfg(test)]
            pub const ALL: &'static [T] = &[$(T::$name),*];
            /// (Spanish, English)
            pub fn pair(self) -> (&'static str, &'static str) {
                match self { $(T::$name => ($es, $en)),* }
            }
        }
    };
}

macro_rules! plurals {
    ($($name:ident: ($es1:expr, $en1:expr), ($es:expr, $en:expr);)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
        pub enum P { $($name),* }
        impl P {
            #[cfg(test)]
            pub const ALL: &'static [P] = &[$(P::$name),*];
            /// ((one in Spanish, one in English), (many in Spanish, many in English))
            pub fn forms(self) -> ((&'static str, &'static str), (&'static str, &'static str)) {
                match self { $(P::$name => (($es1, $en1), ($es, $en))),* }
            }
        }
    };
}

plurals! {
    Outlines: ("{n} contorno", "{n} outline"), ("{n} contornos", "{n} outlines");
    Components: ("{n} componente", "{n} component"), ("{n} componentes", "{n} components");
    DrawnCount: ("{drawn} de {n} letra dibujada", "{drawn} of {n} glyph drawn"), ("{drawn} de {n} letras dibujadas", "{drawn} of {n} glyphs drawn");
    Progress: ("Progreso: {drawn} de {n} letra ({percent} %)", "Progress: {drawn} of {n} glyph ({percent}%)"), ("Progreso: {drawn} de {n} letras ({percent} %)", "Progress: {drawn} of {n} glyphs ({percent}%)");
    Imported: ("Se importó {n} letra en el máster {master}", "Imported {n} glyph into master {master}"), ("Se importaron {n} letras en el máster {master}", "Imported {n} glyphs into master {master}");
    Exported: ("{n} archivo exportado en {folder}", "Exported {n} file to {folder}"), ("{n} archivos exportados en {folder}", "Exported {n} files to {folder}");
    PointsSelected: ("{n} punto seleccionado", "{n} point selected"), ("{n} puntos seleccionados", "{n} points selected");
    AddedToGroups: ("Se sumó {n} lugar a grupos de kerning", "Added {n} slot to kerning groups"), ("Se sumaron {n} lugares a grupos de kerning", "Added {n} slots to kerning groups");
    ClipboardText: ("GlyphCraft: {n} contorno", "GlyphCraft: {n} outline"), ("GlyphCraft: {n} contornos", "GlyphCraft: {n} outlines");
    Copied: ("Copiado: {n} contorno", "Copied {n} outline"), ("Copiados: {n} contornos", "Copied {n} outlines");
    Cut: ("Cortado: {n} contorno", "Cut {n} outline"), ("Cortados: {n} contornos", "Cut {n} outlines");
    Pasted: ("Pegado: {n} contorno", "Pasted {n} outline"), ("Pegados: {n} contornos", "Pasted {n} outlines");
    Duplicated: ("Duplicado: {n} contorno", "Duplicated {n} outline"), ("Duplicados: {n} contornos", "Duplicated {n} outlines");
    Substitutions: ("{n} sustitución", "{n} substitution"), ("{n} sustituciones", "{n} substitutions");
    Adjustments: ("{n} ajuste", "{n} adjustment"), ("{n} ajustes", "{n} adjustments");
    Incompatible: ("⚠ {n} letra con puntos distintos: {names}", "⚠ {n} glyph with differing points: {names}"), ("⚠ {n} letras con puntos distintos: {names}", "⚠ {n} glyphs with differing points: {names}");
    MinutesAgo: ("hace un minuto", "a minute ago"), ("hace {n} minutos", "{n} minutes ago");
    HoursAgo: ("hace {n} hora", "{n} hour ago"), ("hace {n} horas", "{n} hours ago");
    DaysAgo: ("hace {n} día", "{n} day ago"), ("hace {n} días", "{n} days ago");
}

texts! {
    // ---------------------------------------------------------------- menus
    MenuFile: "Archivo", "File";
    MenuEdit: "Editar", "Edit";
    MenuView: "Ver", "View";
    MenuTabs: "Pestañas", "Tabs";
    MenuNewFont: "Nueva fuente", "New font";
    MenuOpen: "Abrir…", "Open…";
    Save: "Guardar", "Save";
    MenuSaveAs: "Guardar como…", "Save as…";
    MenuImport: "Importar TTF / OTF…", "Import TTF / OTF…";
    MenuExportNow: "Exportar ahora", "Export now";
    Undo: "Deshacer", "Undo";
    Redo: "Rehacer", "Redo";
    CopyOutlines: "Copiar contornos", "Copy outlines";
    CutOutlines: "Cortar contornos", "Cut outlines";
    PasteOutlines: "Pegar contornos", "Paste outlines";
    DuplicateOutlines: "Duplicar contornos", "Duplicate outlines";
    ViewGrid: "Mostrar grilla ({key})", "Show grid ({key})";
    ViewBackground: "Mostrar otro máster de fondo ({key})", "Show other master behind ({key})";
    FontName: "Fuente: {name}", "Font: {name}";
    UnsavedMark: "• sin guardar", "• unsaved";
    // ---------------------------------------------------------- macOS menu
    MacAbout: "Acerca de GlyphCraft", "About GlyphCraft";
    MacServices: "Servicios", "Services";
    MacHide: "Ocultar GlyphCraft", "Hide GlyphCraft";
    MacHideOthers: "Ocultar otros", "Hide Others";
    MacShowAll: "Mostrar todo", "Show All";
    MacQuit: "Salir de GlyphCraft", "Quit GlyphCraft";
    // ----------------------------------------------------------------- tabs
    TabOverview: "Vista general", "Overview";
    TabKerning: "Espaciado y kerning", "Spacing & kerning";
    TabInfo: "Info de la fuente", "Font info";
    TabFeatures: "Funciones OpenType", "OpenType features";
    TabColor: "Color", "Color";
    TabHinting: "Hinting", "Hinting";
    TabExport: "Exportar", "Export";
    TabExtensions: "Extensiones", "Extensions";
    TabSettings: "Ajustes", "Settings";
    // --------------------------------------------------------------- status
    Ready: "Listo", "Ready";
    Undone: "Deshecho", "Undone";
    Redone: "Rehecho", "Redone";
    FilterFonts: "Fuentes", "Fonts";
    ExportError: "Error al exportar: {error}", "Export failed: {error}";
    // ------------------------------------------------------------- overview
    OvAll: "Todos", "All";
    OvUpper: "Mayúsculas", "Uppercase";
    OvLower: "Minúsculas", "Lowercase";
    OvDigits: "Números", "Figures";
    OvPunct: "Signos", "Punctuation";
    OvAccented: "Acentuadas", "Accented";
    OvOther: "Ligaduras y alternativas", "Ligatures & alternates";
    OvEmpty: "Sin dibujar", "Empty";
    OvDrawn: "Dibujadas", "Drawn";
    SearchHint: "Buscar nombre o letra", "Search name or character";
    ViewAt: "Ver en:", "Show:";
    EmptyCell: "vacía", "empty";
    // ----------------------------------------------------------- side panel
    Master: "Máster", "Master";
    Preview: "Vista previa", "Preview";
    Selection: "Selección", "Selection";
    PickInGrid: "Elegí una letra en la grilla.", "Pick a glyph in the grid.";
    SelectedGlyph: "Letra seleccionada", "Selected glyph";
    UnicodeValue: "Unicode: {code}", "Unicode: {code}";
    WidthValue: "Ancho: {width}", "Width: {width}";
    MastersDontMatch: "⚠ Los másteres no son compatibles: no se puede interpolar esta letra.", "⚠ The masters don’t match: this glyph can’t be interpolated.";
    UsedIn: "Usada como componente en: {names}", "Used as a component in: {names}";
    OpenToDraw: "✏ Abrir para dibujar", "✏ Open to draw";
    BuildComposite: "Armar con componentes ({base} + {accent})", "Build from components ({base} + {accent})";
    BuildCompositeTip: "Usa la letra base y el acento; si cambiás la base, se actualiza sola", "Uses the base glyph and the accent; it updates when you change the base";
    DuplicateAlternate: "Duplicar como alternativa (.alt)", "Duplicate as alternate (.alt)";
    ClearMaster: "Borrar dibujo de este máster", "Clear this master’s drawing";
    NewGlyph: "Nueva letra", "New glyph";
    NameOrCharacter: "nombre o carácter", "name or character";
    Add: "Agregar", "Add";
    AlreadyExists: "Ya existe «{name}»", "“{name}” already exists";
    // -------------------------------------------------------------- filters
    Filters: "Filtros", "Filters";
    FilterBold: "Engrosar", "Embolden";
    FilterBoldTip: "Hace los trazos más gruesos (mantiene el espaciado)", "Makes strokes heavier (keeps the spacing)";
    FilterThin: "Afinar", "Lighten";
    FilterThinTip: "Hace los trazos más finos", "Makes strokes lighter";
    FilterSlant: "Inclinar 12°", "Slant 12°";
    FilterSlantTip: "Cursiva mecánica", "Mechanical oblique";
    FilterRound: "Redondear a la grilla", "Round to grid";
    FilterRoundTip: "Ajusta cada punto a la grilla", "Snaps every point to the grid";
    FilterReverse: "Invertir dirección", "Reverse direction";
    FilterReverseTip: "Da vuelta el sentido de los contornos", "Flips the direction of the outlines";
    FilterFix: "Corregir dirección", "Correct direction";
    FilterFixTip: "Exteriores horarios, huecos antihorarios", "Outer outlines clockwise, counters counter-clockwise";
    FilterDoubled: "Quitar puntos repetidos", "Remove doubled points";
    FilterDoubledTip: "Limpia puntos superpuestos", "Cleans up points on top of each other";
    FilterGrow: "Agrandar 10%", "Scale up 10%";
    FilterGrowTip: "Escala desde la línea base", "Scales from the baseline";
    FilterShrink: "Achicar 10%", "Scale down 10%";
    FilterShrinkTip: "Escala desde la línea base", "Scales from the baseline";
    FilterMirror: "Espejar", "Mirror";
    FilterMirrorTip: "Refleja horizontalmente", "Flips horizontally";
    FiltersAllMasters: "Shift+clic: aplicar a todos los másteres", "Shift-click: apply to all masters";
    FilterApplied: "Filtro aplicado", "Filter applied";
    // ----------------------------------------------------------- glyph panel
    OutlinesTitle: "Contornos", "Outlines";
    Copy: "Copiar", "Copy";
    CutShort: "Cortar", "Cut";
    Paste: "Pegar", "Paste";
    Duplicate: "Duplicar", "Duplicate";
    HelpPen: "Pluma: clic para agregar puntos, arrastrá para hacer curvas. Clic en el primer punto cierra el contorno.", "Pen: click to add points, drag to make curves. Click the first point to close the outline.";
    HelpPoints: "Puntos: clic o recuadro para seleccionar, arrastrá para mover. Doble clic: curva ↔ esquina.", "Points: click or drag a box to select, drag to move. Double-click: curve ↔ corner.";
    HelpHand: "Arrastrá para mover el lienzo.", "Drag to move the canvas.";
    HelpZoom: "Clic para acercar, Alt+clic para alejar.", "Click to zoom in, Alt-click to zoom out.";
    HelpRect: "Arrastrá para dibujar un rectángulo.", "Drag to draw a rectangle.";
    HelpEllipse: "Arrastrá para dibujar una elipse.", "Drag to draw an ellipse.";
    SmoothPoint: "Punto suave (curva continua)", "Smooth point (continuous curve)";
    ReverseOutline: "Invertir contorno", "Reverse outline";
    OpenOutline: "Abrir contorno", "Open outline";
    CloseOutline: "Cerrar contorno", "Close outline";
    StartPoint: "Primer punto", "Start point";
    StartPointTip: "Hace que este punto sea el inicio del contorno", "Makes the outline start at this point";
    Spacing: "Espaciado", "Spacing";
    LeftBearing: "Margen izquierdo", "Left sidebearing";
    RightBearing: "Margen derecho", "Right sidebearing";
    Width: "Ancho", "Width";
    ComponentsTitle: "Componentes", "Components";
    OpenComponent: "Abrir el componente", "Open the component";
    PickGlyph: "elegir letra…", "pick a glyph…";
    Decompose: "Descomponer (convertir en contornos)", "Decompose (turn into outlines)";
    UpdatesToo: "Al cambiar esta letra se actualizan: {names}", "Changing this glyph also updates: {names}";
    Interpolation: "Másteres e interpolación", "Masters & interpolation";
    Compatible: "✔ Compatible: los pesos intermedios se generan solos", "✔ Compatible: in-between weights come for free";
    PointsDiffer: "⚠ Puntos distintos entre másteres", "⚠ Points differ between masters";
    CopyToMasters: "Copiar este dibujo a los otros másteres", "Copy this drawing to the other masters";
    // --------------------------------------------------------------- editor
    ToolGrid: "Grilla", "Grid";
    ToolGridTip: "Grilla ({key})", "Grid ({key})";
    ToolBackground: "Otro máster de fondo", "Other master behind";
    ToolBackgroundTip: "Otro máster de fondo ({key})", "Other master behind ({key})";
    ToolFit: "Encuadrar", "Fit to window";
    ToolFitTip: "Encuadrar (v)", "Fit to window (v)";
    TryText: "Probar con texto:", "Try with text:";
    InsertChar: "Insertar «{c}»", "Insert “{c}”";
    OutlineClosed: "Contorno cerrado", "Outline closed";
    GuideTop: "límite superior", "top limit";
    GuideCap: "mayúsculas", "cap height";
    GuideXHeight: "altura x", "x-height";
    GuideBase: "línea base", "baseline";
    GuideDescender: "descendentes", "descender";
    GuideBottom: "límite inferior", "bottom limit";
    LeftShort: "izq", "LSB";
    RightShort: "der", "RSB";
    // ----------------------------------------------------- sample sentences
    PreviewSample: "Hola nadie ha leído FIN 10.", "Hello and a fine old lion. FIN 10.";
    FeatureSample: "fina Tal", "fine Tan";
    HintingSample: "Hola EL FIN", "Hello FIN";
    KerningSample: "Tía FIN 10.", "The FIN 10.";
    // -------------------------------------------------------------- kerning
    TextLabel: "Texto:", "Text:";
    KerningFooter: "Máster: {master}   ·   clic en una letra para elegir el par, flechas izquierda y derecha para ajustarlo", "Master: {master}   ·   click a glyph to pick the pair, left and right arrows to adjust it";
    GlyphOnLeft: "{glyph}, a la izquierda:", "{glyph}, on the left:";
    GlyphOnRight: "{glyph}, a la derecha:", "{glyph}, on the right:";
    NoGroupShort: "sin grupo", "no group";
    NoGroup: "Sin grupo", "No group";
    NewGroup: "Grupo nuevo [{glyph}]", "New group [{glyph}]";
    AppliesToGroup: "Vale para el grupo: {left}  +  {right}", "Applies to the group: {left}  +  {right}";
    MakeException: "Dar un valor propio a este par", "Make an exception for this pair";
    IsException: "Este par tiene valor propio: gana sobre el grupo.", "This pair is an exception: it overrides the group.";
    BackToGroup: "Volver al valor del grupo", "Go back to the group value";
    ArrowsAdjust: "Las flechas del teclado ajustan el par (Shift ×10)", "Arrow keys adjust the pair (Shift ×10)";
    PairGroups: "Grupos de este par", "Groups in this pair";
    RightGlyphSpacing: "Espaciado de la letra derecha", "Spacing of the right glyph";
    SelectedPair: "Par seleccionado", "Selected pair";
    ClickForPair: "Hacé clic en una letra para elegir el par que forma con la anterior.", "Click a glyph to pick the pair it makes with the one before it.";
    Groups: "Grupos", "Groups";
    GroupsShare: "Las letras de un grupo comparten su kerning.", "Glyphs in a group share their kerning.";
    GroupAccented: "Agrupar letras acentuadas", "Group accented glyphs";
    AlreadyGrouped: "Las acentuadas ya estaban agrupadas", "Accented glyphs were already grouped";
    GroupsOnLeft: "A la izquierda del par ({count})", "Left side of the pair ({count})";
    GroupsOnRight: "A la derecha del par ({count})", "Right side of the pair ({count})";
    AllPairs: "Todos los pares", "All pairs";
    DeletePair: "Borrar el par", "Delete the pair";
    // ------------------------------------------------------------ clipboard
    PickAPoint: "Elegí al menos un punto del contorno", "Select at least one point of the outline";
    NothingCopied: "No hay contornos copiados", "No outlines copied";
    // ------------------------------------------------------------- session
    AutosaveFailed: "No se pudo autoguardar: {error}", "Autosave failed: {error}";
    RecoveryUnreadable: "No se pudo leer la copia de recuperación", "Couldn’t read the recovery copy";
    Recovered: "Recuperado. Guardá para no perderlo.", "Recovered. Save it so you don’t lose it.";
    NewFontDone: "Fuente nueva", "New font";
    ProjectOpened: "Proyecto abierto", "Project opened";
    ProjectFilter: "Proyecto de GlyphCraft", "GlyphCraft project";
    SavedTo: "Guardado en {path}", "Saved to {path}";
    SaveFailed: "No se pudo guardar: {error}", "Couldn’t save: {error}";
    UnsavedTitle: "Hay cambios sin guardar", "You have unsaved changes";
    LoseOnClose: "Si cerrás sin guardar, se pierden.", "If you close without saving, they’ll be lost.";
    LoseOnNew: "Si creás otra fuente sin guardar, se pierden.", "If you start a new font without saving, they’ll be lost.";
    LoseOnOpen: "Si abrís otro proyecto sin guardar, se pierden.", "If you open another project without saving, they’ll be lost.";
    DontSave: "No guardar", "Don’t save";
    Cancel: "Cancelar", "Cancel";
    RecoveryTitle: "Hay trabajo para recuperar", "There’s work to recover";
    AnUnsavedFont: "una fuente sin guardar", "an unsaved font";
    Quoted: "«{name}»", "“{name}”";
    RecoveryBody: "GlyphCraft no se cerró bien. Hay una copia de {name}, {when}.", "GlyphCraft didn’t close properly. There’s a copy of {name}, saved {when}.";
    Recover: "Recuperar", "Recover";
    Discard: "Descartar", "Discard";
    NotNow: "Ahora no", "Not now";
    // ------------------------------------------------------------ font info
    FontData: "Datos de la fuente", "Font details";
    Family: "Familia", "Family";
    Style: "Estilo", "Style";
    Version: "Versión", "Version";
    Designer: "Diseño", "Designer";
    Copyright: "Copyright", "Copyright";
    UnitsPerEm: "Unidades por em", "Units per em";
    VerticalMetrics: "Líneas guía", "Vertical metrics";
    TopLimit: "Límite superior", "Top limit";
    CapHeight: "Mayúsculas", "Cap height";
    XHeight: "Altura x", "x-height";
    Baseline: "Línea base", "Baseline";
    Descender: "Descendentes", "Descender";
    BottomLimit: "Límite inferior", "Bottom limit";
    TypeFeatures: "Funciones tipográficas", "Typographic features";
    EditFeatures: "Editar funciones OpenType…", "Edit OpenType features…";
    DesignAxis: "Eje de diseño", "Design axis";
    AxisTag: "Etiqueta", "Tag";
    Name: "Nombre", "Name";
    Masters: "Másteres", "Masters";
    Position: "Posición", "Location";
    AddMaster: "+ Máster (copia del actual)", "+ Master (copy of current)";
    NewMasterName: "Máster {n}", "Master {n}";
    AddVariable: "+ Variable", "+ Variable";
    AddVariableTip: "Un número por máster que se usa como $nombre en las funciones OpenType", "One number per master, used as $name in the OpenType features";
    Instances: "Instancias", "Instances";
    NewInstanceName: "Nueva", "New";
    AddInstance: "+ Instancia", "+ Instance";
    WeightInstances: "Generar instancias de peso", "Generate weight instances";
    WeightInstancesTip: "Crea los pesos estándar que caen entre los másteres", "Creates the standard weights that fall between the masters";
    Compatibility: "Compatibilidad", "Compatibility";
    AllInterpolate: "✔ Todas las letras se pueden interpolar", "✔ Every glyph can be interpolated";
    // ------------------------------------------------------------- features
    TryIt: "Probar", "Try it";
    GlyphList: "Glifos: {names}", "Glyphs: {names}";
    Review: "Revisión", "Check";
    NoErrors: "✔ Sin errores", "✔ No errors";
    VarsPerInstance: "Variables por instancia", "Variables per instance";
    SyntaxHelp: "Sintaxis: sub a by b;  sub f i by f_i;  sub T a' by a.alt;  pos T o -5;  pos T o $variable;  @clase = [a b c];", "Syntax: sub a by b;  sub f i by f_i;  sub T a' by a.alt;  pos T o -5;  pos T o $variable;  @class = [a b c];";
    FeatureCode: "Código de funciones OpenType", "OpenType feature code";
    ErrMissingBrace: "línea {line}: falta '{' después de feature {tag}", "line {line}: missing '{' after feature {tag}";
    ErrExpectedClose: "línea {line}: se esperaba '} {tag};'", "line {line}: expected '} {tag};'";
    ErrNoClass: "línea {line}: la clase {name} no existe", "line {line}: the class {name} doesn’t exist";
    ErrNoGlyph: "línea {line}: no existe el glifo '{name}'", "line {line}: there is no glyph '{name}'";
    ErrOutsideFeature: "línea {line}: regla fuera de un bloque feature", "line {line}: rule outside a feature block";
    ErrNeedsBy: "línea {line}: la regla sub necesita 'by'", "line {line}: a sub rule needs 'by'";
    ErrPosForm: "línea {line}: usá 'pos IZQ DER valor;'", "line {line}: use 'pos LEFT RIGHT value;'";
    ErrNoVariable: "línea {line}: la variable ${name} no está definida en los másteres", "line {line}: the variable ${name} isn’t defined in the masters";
    ErrUnknown: "línea {line}: no entiendo '{name}'", "line {line}: don’t understand '{name}'";
    ErrUnclosed: "falta cerrar feature {tag}", "feature {tag} is never closed";
    // ---------------------------------------------------------------- color
    PaletteTitle: "Paleta (CPAL)", "Palette (CPAL)";
    AddColor: "+ Color", "+ Color";
    EditColor: "Editar color", "Edit color";
    Opacity: "Opacidad", "Opacity";
    PickToColor: "Elegí una letra en la Vista general para darle color.", "Pick a glyph in the Overview to color it.";
    ColorLayers: "Capas de color de «{name}» (COLR)", "Color layers of “{name}” (COLR)";
    NoOwnOutlines: "Esta letra no tiene contornos propios en este máster.", "This glyph has no outlines of its own in this master.";
    OutlineNumber: "Contorno {n}", "Outline {n}";
    ColorNumber: "Color {n}", "Color {n}";
    TextColor: "Color del texto", "Text color";
    BitmapEmoji: "Emoji en mapa de bits (sbix)", "Bitmap emoji (sbix)";
    HasImage: "✔ Tiene una imagen PNG propia.", "✔ Has its own PNG image.";
    RemoveImage: "Quitar imagen", "Remove image";
    NoImage: "Sin imagen: al exportar con sbix se usa el dibujo en color.", "No image: an sbix export uses the color drawing.";
    ImportPng: "Importar PNG…", "Import PNG…";
    IncludeSbix: "Incluir mapas de bits sbix al exportar", "Include sbix bitmaps when exporting";
    // -------------------------------------------------------------- hinting
    HintingMode: "Modo de hinting", "Hinting mode";
    NoHinting: "Sin hinting", "No hinting";
    TrueTypeAuto: "TrueType automático", "TrueType auto";
    PostScriptAuto: "PostScript automático", "PostScript auto";
    HintingHelp: "El hinting ajusta la línea base, la altura x y las mayúsculas a píxeles enteros para que las letras se vean nítidas en tamaños chicos. TrueType ajusta también los trazos verticales; PostScript define zonas de alineación (blue zones) en el archivo OTF.", "Hinting snaps the baseline, x-height and cap height to whole pixels so glyphs look crisp at small sizes. TrueType also adjusts the vertical stems; PostScript defines alignment zones (blue zones) in the OTF file.";
    // --------------------------------------------------------------- export
    Formats: "Formatos", "Formats";
    FormatOtf: "OTF — OpenType con curvas PostScript (CFF)", "OTF — OpenType with PostScript (CFF) outlines";
    FormatTtf: "TTF — TrueType", "TTF — TrueType";
    FormatWoff: "Web — WOFF + página de prueba HTML", "Web — WOFF + HTML test page";
    FormatVariable: "Variable — una sola fuente con todos los pesos (fvar/gvar)", "Variable — a single font with every weight (fvar/gvar)";
    FormatSbix: "Emoji en mapa de bits (sbix de Apple)", "Bitmap emoji (Apple sbix)";
    ExportNote: "Las capas de color se exportan siempre como COLR/CPAL; el kerning y las funciones tipográficas se incluyen en cada archivo.", "Color layers are always exported as COLR/CPAL; kerning and typographic features go into every file.";
    Folder: "Carpeta", "Folder";
    Choose: "Elegir…", "Choose…";
    ExportAll: "Exportar todo", "Export all";
    Result: "Resultado", "Result";
    ShowInFinder: "Mostrar en Finder", "Show in Finder";
    ExportFolderName: "Fuentes exportadas", "Exported Fonts";
    DefaultFileName: "Fuente", "Font";
    NotMerged: "⚠ No se unieron las formas de «{name}»: {error}", "⚠ Couldn’t merge the shapes of “{name}”: {error}";
    UnionFailed: "no se pudo calcular la unión", "the union couldn’t be computed";
    NeedTwoMasters: "Hacen falta al menos dos másteres para una fuente variable.", "A variable font needs at least two masters.";
    FolderFailed: "No se pudo crear la carpeta: {error}", "Couldn’t create the folder: {error}";
    // ------------------------------------------------------------ extensions
    ScriptsTitle: "Scripts y plugins (Python)", "Scripts & plugins (Python)";
    NewScript: "+ Nuevo script", "+ New script";
    MyScript: "Mi script {n}", "My script {n}";
    OpenPlugins: "Abrir carpeta de plugins", "Open plugins folder";
    RefreshList: "Actualizar lista", "Refresh list";
    ScriptsHelp: "Cada script recibe la fuente como JSON, puede cambiarla y la app la vuelve a cargar (se puede deshacer).", "Each script gets the font as JSON and can change it; the app then reloads it (you can undo).";
    PickScript: "Elegí un script de la lista o creá uno nuevo.", "Pick a script from the list or create a new one.";
    SaveScript: "💾 Guardar", "💾 Save";
    ScriptSaved: "Script guardado", "Script saved";
    Run: "▶ Ejecutar", "▶ Run";
    FontUpdated: "(la fuente se actualizó — ⌘Z para deshacer)", "(the font was updated — ⌘Z to undo)";
    Output: "Salida", "Output";
    PythonFailed: "No se pudo ejecutar python3: {error}", "Couldn’t run python3: {error}";
    ScriptFailed: "El script terminó con error:\n{output}", "The script ended with an error:\n{output}";
    BadJson: "El script dejó un JSON inválido: {error}", "The script left invalid JSON: {error}";
    // --------------------------------------------------------------- files
    NotAProject: "El archivo no es un proyecto válido: {error}", "This file isn’t a valid project: {error}";
    FontUnreadable: "No se pudo leer la fuente: {error}", "Couldn’t read the font: {error}";
    // ------------------------------------------------------------- settings
    Appearance: "Apariencia", "Appearance";
    ThemeDark: "Oscuro", "Dark";
    ThemeLight: "Claro", "Light";
    ThemeContrast: "Alto contraste", "High contrast";
    InterfaceSize: "Tamaño de la interfaz", "Interface size";
    Language: "Idioma / Language", "Idioma / Language";
    LanguageAuto: "Automático", "Automatic";
    // each language is named in itself
    LanguageSpanish: "Español", "Español";
    LanguageEnglish: "English", "English";
    Behavior: "Comportamiento", "Behavior";
    GridSize: "Tamaño de la grilla", "Grid size";
    SampleText: "Texto de prueba", "Sample text";
    Shortcuts: "Atajos de teclado (herramientas)", "Keyboard shortcuts (tools)";
    RestoreShortcuts: "Restaurar atajos", "Restore shortcuts";
    FixedShortcuts: "Fijos: ⌘N nueva · ⌘O abrir · ⌘S guardar · ⌘E exportar · ⌘Z deshacer · ⌘K kerning · ⌘D info · ⌘W cerrar pestaña · flechas mueven puntos", "Fixed: ⌘N new · ⌘O open · ⌘S save · ⌘E export · ⌘Z undo · ⌘K kerning · ⌘D info · ⌘W close tab · arrows move points";
    ActionPen: "Pluma", "Pen";
    ActionPoints: "Puntos", "Points";
    ActionHand: "Mover lienzo", "Hand";
    ActionZoom: "Zoom", "Zoom";
    ActionRect: "Rectángulo", "Rectangle";
    ActionEllipse: "Elipse", "Ellipse";
    ActionGrid: "Mostrar grilla", "Show grid";
    ActionClose: "Cerrar contorno", "Close outline";
    ActionBackground: "Mostrar fondo", "Show background";
    // ------------------------------------------------------- new projects
    AxisName: "Peso", "Weight";
    BlankFeatures: "# Funciones OpenType de tu fuente\n", "# Your font’s OpenType features\n";
    SampleFeatures: "# Funciones OpenType (sintaxis parecida a .fea)\n# Las variables $nombre se definen por máster en Info de la fuente\n# y se interpolan para cada instancia.\n\n@redondas = [o e a];\n\nfeature liga {\n    sub f i by f_i;\n} liga;\n\nfeature ss01 {\n    sub a by a.alt;\n} ss01;\n\nfeature calt {\n    # regla contextual: 'a' después de T usa la alternativa\n    sub T a' by a.alt;\n} calt;\n\nfeature kern {\n    pos T o $kernTo;\n    pos T @redondas $kernTo;\n} kern;\n", "# OpenType features (a syntax like .fea)\n# $name variables are set per master in Font info\n# and interpolated for every instance.\n\n@round = [o e a];\n\nfeature liga {\n    sub f i by f_i;\n} liga;\n\nfeature ss01 {\n    sub a by a.alt;\n} ss01;\n\nfeature calt {\n    # contextual rule: 'a' after T takes the alternate\n    sub T a' by a.alt;\n} calt;\n\nfeature kern {\n    pos T o $kernTo;\n    pos T @round $kernTo;\n} kern;\n";
    // ------------------------------------------- macOS permission questions
    WhyDesktop: "Para exportar tus fuentes al Escritorio y abrir proyectos guardados ahí.", "To export your fonts to the Desktop and open projects saved there.";
    WhyDocuments: "Para abrir y guardar tus proyectos.", "To open and save your projects.";
    WhyDownloads: "Para abrir fuentes y proyectos descargados.", "To open downloaded fonts and projects.";
    // ------------------------------------------------------ example scripts
    ScriptHeader: "# Script para GlyphCraft\n# Se ejecuta con: python3 script.py fuente.json\n# Leé el JSON, cambialo y guardalo en el mismo archivo: la app lo vuelve a cargar.\n# Cada glifo tiene 'layers' (una por máster) con 'contours' -> 'pts' -> 'p' {x, y}.\nimport json, sys\npath = sys.argv[1]\nfont = json.load(open(path))\n", "# GlyphCraft script\n# Run with: python3 script.py font.json\n# Read the JSON, change it and save it to the same file: the app reloads it.\n# Each glyph has 'layers' (one per master) with 'contours' -> 'pts' -> 'p' {x, y}.\nimport json, sys\npath = sys.argv[1]\nfont = json.load(open(path))\n";
    NewScriptBody: "# tu código acá\nn = len(font['glyphs'])\nprint(font['family'], 'tiene', n, 'letra' if n == 1 else 'letras')\n", "# your code here\nn = len(font['glyphs'])\nprint(font['family'], 'has', n, 'glyph' if n == 1 else 'glyphs')\n";
    ExampleEmptyName: "Listar letras vacías.py", "List empty glyphs.py";
    ExampleEmptyBody: "empty = [g['name'] for g in font['glyphs'] if not any(l['contours'] or l['components'] for l in g['layers'])]\nprint(len(empty), 'letra sin dibujar:' if len(empty) == 1 else 'letras sin dibujar:')\nprint(' '.join(empty))\n", "empty = [g['name'] for g in font['glyphs'] if not any(l['contours'] or l['components'] for l in g['layers'])]\nprint(len(empty), 'empty glyph:' if len(empty) == 1 else 'empty glyphs:')\nprint(' '.join(empty))\n";
    ExampleRoundName: "Redondear coordenadas.py", "Round coordinates.py";
    ExampleRoundBody: "def r(v):\n    return None if v is None else {'x': round(v['x']), 'y': round(v['y'])}\nfor g in font['glyphs']:\n    for l in g['layers']:\n        for c in l['contours']:\n            for p in c['pts']:\n                p['p'] = r(p['p']); p['hin'] = r(p.get('hin')); p['hout'] = r(p.get('hout'))\njson.dump(font, open(path, 'w'))\nprint('Listo: coordenadas redondeadas')\n", "def r(v):\n    return None if v is None else {'x': round(v['x']), 'y': round(v['y'])}\nfor g in font['glyphs']:\n    for l in g['layers']:\n        for c in l['contours']:\n            for p in c['pts']:\n                p['p'] = r(p['p']); p['hin'] = r(p.get('hin')); p['hout'] = r(p.get('hout'))\njson.dump(font, open(path, 'w'))\nprint('Done: coordinates rounded')\n";
    ExampleSpaceName: "Más aire a todas las letras.py", "Loosen all spacing.py";
    ExampleSpaceBody: "for g in font['glyphs']:\n    for l in g['layers']:\n        l['left'] -= 1\n        l['right'] += 1\njson.dump(font, open(path, 'w'))\nn = len(font['glyphs'])\nprint('Sumé 1 unidad de cada lado a', n, 'letra' if n == 1 else 'letras')\n", "for g in font['glyphs']:\n    for l in g['layers']:\n        l['left'] -= 1\n        l['right'] += 1\njson.dump(font, open(path, 'w'))\nn = len(font['glyphs'])\nprint('Added 1 unit on each side of', n, 'glyph' if n == 1 else 'glyphs')\n";
}

/// Strings for judging spacing: letters, the same in both languages.
pub const SPACING_SAMPLES: [&str; 3] = ["AVATAR LTFa VATE Tele", "HOHOHAHOVOVOTO", "nanonoenadal"];

/// The names OpenType gives to the standard weights. They go into the font.
pub const WEIGHT_NAMES: [(f64, &str); 9] = [(100.0, "Thin"), (200.0, "ExtraLight"), (300.0, "Light"), (400.0, "Regular"), (500.0, "Medium"), (600.0, "SemiBold"), (700.0, "Bold"), (800.0, "ExtraBold"), (900.0, "Black")];

/// Example scripts as earlier versions wrote them (Spanish only), so that an
/// untouched copy is still recognised and can be brought up to date.
pub const OLD_EXAMPLE_EMPTY: &str = "empty = [g['name'] for g in font['glyphs'] if not any(l['contours'] or l['components'] for l in g['layers'])]\nprint(len(empty), 'letras sin dibujar:')\nprint(' '.join(empty))\n";
pub const OLD_EXAMPLE_SPACE: &str = "for g in font['glyphs']:\n    for l in g['layers']:\n        l['left'] -= 1\n        l['right'] += 1\njson.dump(font, open(path, 'w'))\nprint('Sumé 1 unidad de cada lado a', len(font['glyphs']), 'letras')\n";

/// The questions macOS shows before letting the app into a folder, as the
/// `InfoPlist.strings` of one language (used by crear-app.command).
pub fn info_plist_strings(lang: Lang) -> String {
    [("NSDesktopFolderUsageDescription", T::WhyDesktop), ("NSDocumentsFolderUsageDescription", T::WhyDocuments), ("NSDownloadsFolderUsageDescription", T::WhyDownloads)]
        .iter()
        .map(|(key, text)| format!("{key} = \"{}\";\n", t_in(*text, lang)))
        .collect()
}
