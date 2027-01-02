//! Every text that is shown to the person, in each language, side by side, so that none can be forgotten.
//! Only the box with figures (F12) stays in English: it is for measuring, and its lines are compared between versions.
//!
//! `{}` stands for names and numbers, always in the same order in all languages.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    Italian,
}

static ITALIAN: AtomicBool = AtomicBool::new(false);

pub fn speak(language: Language) {
    ITALIAN.store(language == Language::Italian, Relaxed);
}

pub fn language() -> Language {
    match ITALIAN.load(Relaxed) {
        true => Language::Italian,
        false => Language::English,
    }
}

/// One text in every language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Text {
    en: &'static str,
    it: &'static str,
}

impl Text {
    /// The same in all languages.
    pub const fn same(text: &'static str) -> Text {
        Text { en: text, it: text }
    }

    pub fn within(self, language: Language) -> &'static str {
        match language {
            Language::English => self.en,
            Language::Italian => self.it,
        }
    }

    /// In the language of now.
    pub fn now(self) -> &'static str {
        self.within(language())
    }

    /// With something in the place of the first `{}`.
    pub fn with(self, what: impl std::fmt::Display) -> String {
        self.fill(&[&what])
    }

    /// With each part in the place of one `{}`, whatever is in the parts.
    pub fn fill(self, parts: &[&dyn std::fmt::Display]) -> String {
        let mut pieces = self.now().split("{}");
        let mut out = pieces.next().unwrap_or_default().to_owned();
        for (i, piece) in pieces.enumerate() {
            match parts.get(i) {
                Some(part) => out += &part.to_string(),
                None => out += "{}",
            }
            out += piece;
        }
        out
    }
}

/// The names that were typed or are shown are the same whatever language is on.
pub fn is(text: Text, typed: &str) -> bool {
    let typed = typed.to_lowercase();
    [text.en, text.it].iter().any(|t| t.to_lowercase() == typed)
}

/// What the program is called, in every language.
pub const NAME: &str = "Comet";

/// The title of a window, as the taskbar shows it.
pub fn titled(what: &str) -> String {
    format!("{what} - {NAME}")
}

macro_rules! words {
    ($($(#[$about:meta])* $name:ident = $en:literal, $it:literal;)*) => {
        $($(#[$about])* pub const $name: Text = Text { en: $en, it: $it };)*
        #[cfg(test)]
        pub const ALL: &[Text] = &[$($name),*];
    };
}

/// Used in more than one place.
pub mod common {
    use super::Text;
    words! {
        HOME = "Home", "Home";
        BIN = "Recycle Bin", "Cestino";
        THIS_PC = "This PC", "Questo PC";
        /// Also the name of the folder that is made.
        NEW_FOLDER = "New folder", "Nuova cartella";
        OPEN = "Open", "Apri";
        CUT = "Cut", "Taglia";
        COPY = "Copy", "Copia";
        PASTE = "Paste", "Incolla";
        DELETE = "Delete", "Elimina";
        RENAME = "Rename", "Rinomina";
        UNDO = "Undo", "Annulla";
        CANCEL = "Cancel", "Annulla";
        OK = "OK", "OK";
        QUOTED = "“{}”", "“{}”";
        REFRESH = "Refresh", "Aggiorna";
        SETTINGS = "Settings", "Impostazioni";
        TWO_PANES = "Two panes", "Due riquadri";
        PREVIEW = "Preview", "Anteprima";
        HIDDEN_FILES = "Hidden files", "File nascosti";
        GRID = "Grid", "Griglia";
        LIST = "List", "Elenco";
        NAME = "Name", "Nome";
        CHANGED = "Changed", "Ultima modifica";
        TYPE = "Type", "Tipo";
        SIZE = "Size", "Dimensione";
        FOLDER = "Folder", "Cartella";
        FOLDERS_FIRST = "Folders first", "Prima le cartelle";
        MIXED = "Mixed", "Insieme";
        FILES_FIRST = "Files first", "Prima i file";
        AS_WINDOWS = "Same as Windows", "Come Windows";
        ONE_ITEM = "1 item", "1 elemento";
        ITEMS = "{} items", "{} elementi";
        MANY_ITEMS = "more than 100,000 items", "più di 100.000 elementi";
        ITEMS_SELECTED = "{} items selected", "{} elementi selezionati";
        /// Free space on a drive.
        FREE = "{} free", "{} liberi";
        FREE_OF = "{} free of {}", "{} liberi su {}";
        /// A type without a name of its own, such as "ABC File".
        SOME_FILE = "{} File", "File {}";
    }
}

/// Keys, as they are called on the keyboard.
pub mod keys {
    use super::Text;
    words! {
        NEW_FOLDER = "Ctrl+Shift+N", "Ctrl+Maiusc+N";
        DELETE = "Del", "Canc";
        BACK = "Alt+Left", "Alt+Sinistra";
        FORWARD = "Alt+Right", "Alt+Destra";
        UP = "Alt+Up", "Alt+Su";
        MOVE_UP = "Alt+Shift+Up", "Alt+Maiusc+Su";
        MOVE_DOWN = "Alt+Shift+Down", "Alt+Maiusc+Giù";
        ENTER = "Enter", "Invio";
        PROPERTIES = "Alt+Enter", "Alt+Invio";
        COPY_PATH = "Ctrl+Shift+C", "Ctrl+Maiusc+C";
        MIDDLE = "Middle click or Ctrl + double click", "Clic centrale o Ctrl + doppio clic";
    }
}

/// Buttons, menus and what is said about files under the mouse.
pub mod controls {
    use super::Text;
    words! {
        NEW = "New", "Nuovo";
        MORE = "More", "Altro";
        SORT = "Sort", "Ordina";
        GROUP = "Group", "Raggruppa";
        BACK = "Back", "Indietro";
        FORWARD = "Forward", "Avanti";
        UP = "Up one folder", "Cartella superiore";
        SEARCH = "Search", "Cerca";
        SEARCH_HINT = "Search {}", "Cerca in {}";
        END_SEARCH = "End the search", "Termina la ricerca";
        NEW_TAB = "New tab", "Nuova scheda";
        CLOSE_TAB = "Close this tab", "Chiudi questa scheda";
        CLOSE_PANE = "Close this pane", "Chiudi questo riquadro";
        PICTURES = "Size of the pictures", "Dimensione delle immagini";
        SIZE_MENU = "Type a size, or choose where it applies", "Scrivi una dimensione o scegli dove vale";
        SIZE_RANGE = "Size, {} to {}", "Dimensione, da {} a {}";
        SIZE_INSIDE = "Use for the folders inside too", "Usa anche per le cartelle all’interno";
        SIZE_ALL = "Use for all folders", "Usa per tutte le cartelle";
        SIZE_SETTINGS = "Use the size from settings", "Usa la dimensione delle impostazioni";
        SELECT_ALL = "Select all", "Seleziona tutto";
        PIN = "Add to favourites", "Aggiungi ai preferiti";
        DRAG_SECTION = "Drag to move this section", "Trascina per spostare questa sezione";
        MOVE_UP = "Move up", "Sposta su";
        MOVE_DOWN = "Move down", "Sposta giù";
        SECTION_UP = "Move section up", "Sposta la sezione su";
        SECTION_DOWN = "Move section down", "Sposta la sezione giù";
        RESET_WIDTH = "Reset sidebar width", "Ripristina la larghezza della barra laterale";
        RESET_ORDER = "Reset sidebar order", "Ripristina l’ordine della barra laterale";
        SIDE_MOVED = "“{}” moved in the sidebar.", "“{}” spostato nella barra laterale.";
        SIDE_RESET = "Sidebar order reset.", "Ordine della barra laterale ripristinato.";
        UNPIN = "Remove from favourites", "Rimuovi dai preferiti";
        EMPTY_BIN = "Empty Recycle Bin…", "Svuota Cestino…";
        UPWARDS = "A to Z, small to large", "Dalla A alla Z, dal piccolo al grande";
        DOWNWARDS = "Z to A, large to small", "Dalla Z alla A, dal grande al piccolo";
        LIKE_ALL = "Use the standard view", "Usa la vista standard";
        READING = "Reading the folder", "Lettura della cartella";
        FOLDER_ONE = "1 folder", "1 cartella";
        FOLDERS = "{} folders", "{} cartelle";
        FILE_ONE = "1 file", "1 file";
        FILES = "{} files", "{} file";
        DIMENSIONS = "Dimensions", "Risoluzione";
        LENGTH = "Length", "Durata";
        CONTAINS = "Contains", "Contiene";
        FREE = "Free", "Spazio libero";
        OPENS_TAB = "opens it in a new tab", "la apre in una nuova scheda";
        PLACES = "Places", "Posizioni";
        FAVOURITES = "Favourites", "Preferiti";
        RECENT = "Recent files", "File recenti";
        NO_FAVOURITES = "No favourites yet. To add one, rest the mouse on a file or folder and click its star, or press Ctrl+D.",
            "Ancora nessun preferito. Per aggiungerne uno, ferma il mouse su un file o una cartella e fai clic sulla stella, oppure premi Ctrl+D.";
        SELECTED = "{} selected", "{} selezionati";
        /// Behind the number of selected items when folders are among them.
        SIZE_IN_FILES = ", {} in files", ", {} nei file";
        /// What is shown while searching, of all there are.
        SOME_ITEMS = "{} of {} items", "{} elementi su {}";
        ONE_SELECTED = "1 selected", "1 selezionato";
        NOT_CONNECTED = "Drive {}: is not connected.", "L’unità {}: non è collegata.";
    }
}

/// Files in groups: the headings, the button and its menu.
/// The columns of the list that are not there by themselves, and what is said about them.
pub mod columns {
    use super::Text;
    words! {
        CREATED = "Created", "Data creazione";
        LENGTH = "Length", "Durata";
        PIXELS = "Dimensions", "Risoluzione";
        TAKEN = "Date taken", "Data scatto";
        ARTIST = "Artist", "Artista";
        ALBUM = "Album", "Album";
        TITLE = "Title", "Titolo";
        RATE = "Frame rate", "Fotogrammi";
        /// Pictures of a film.
        A_SECOND = "{} per second", "{} al secondo";
        COLUMNS = "Columns", "Colonne";
        FIT = "Size column to fit", "Adatta la colonna";
        FIT_ALL = "Size all columns to fit", "Adatta tutte le colonne";
        EVERYWHERE = "Use these columns in all folders", "Usa queste colonne in tutte le cartelle";
        /// What is said after that.
        NOW_EVERYWHERE = "All folders without columns of their own have these now.", "Tutte le cartelle senza colonne proprie ora hanno queste.";
        /// Beside a column that was chosen but has no room.
        NO_ROOM = "no room", "non c’è spazio";
        READING = "Reading details for the order: {} of {}", "Lettura dei dettagli per l’ordine: {} di {}";
        UNKNOWN = "Not known", "Non noto";
        UNDER_1_MIN = "Under 1 minute", "Meno di 1 minuto";
        UNDER_5_MIN = "1 to 5 minutes", "Da 1 a 5 minuti";
        UNDER_20_MIN = "5 to 20 minutes", "Da 5 a 20 minuti";
        UNDER_1_H = "20 minutes to 1 hour", "Da 20 minuti a 1 ora";
        OVER_1_H = "Over 1 hour", "Più di 1 ora";
        UNDER_1_MP = "Under 1 megapixel", "Meno di 1 megapixel";
        UNDER_5_MP = "1 to 5 megapixels", "Da 1 a 5 megapixel";
        UNDER_15_MP = "5 to 15 megapixels", "Da 5 a 15 megapixel";
        OVER_15_MP = "Over 15 megapixels", "Più di 15 megapixel";
    }
}

pub mod groups {
    use super::Text;
    words! {
        DIGITS = "0 to 9", "Da 0 a 9";
        OTHER = "Other", "Altro";
        UNDATED = "Before 1980", "Prima del 1980";
        THIS_YEAR = "Earlier this year", "Prima, quest’anno";
        THIS_MONTH = "Earlier this month", "Prima, questo mese";
        LAST_WEEK = "Last week", "La settimana scorsa";
        THIS_WEEK = "Earlier this week", "Prima, questa settimana";
        YESTERDAY = "Yesterday", "Ieri";
        TODAY = "Today", "Oggi";
        FOLDERS = "Folders", "Cartelle";
        EMPTY = "Empty", "Vuoti";
        UNDER_1_MB = "Under 1 MB", "Meno di 1 MB";
        UNDER_10_MB = "1 to 10 MB", "Da 1 a 10 MB";
        UNDER_100_MB = "10 to 100 MB", "Da 10 a 100 MB";
        UNDER_1_GB = "100 MB to 1 GB", "Da 100 MB a 1 GB";
        OVER_1_GB = "Over 1 GB", "Più di 1 GB";
        GROUP_BY = "Group by", "Raggruppa per";
        GROUP = "Group", "Raggruppa";
        /// The button while there are groups.
        GROUPED = "Group: {}", "Gruppi: {}";
        NONE = "No groups", "Nessun gruppo";
        FOLD_ALL = "Collapse all groups", "Comprimi tutti i gruppi";
        OPEN_ALL = "Expand all groups", "Espandi tutti i gruppi";
        WHY = "Puts files that belong together under a heading.", "Mette sotto un titolo i file che stanno insieme.";
    }
}

/// How large folders are.
pub mod sizes {
    use super::Text;
    words! {
        SO_FAR = "{} so far", "{} finora";
        /// Some of it may not be read.
        AT_LEAST = "at least {}", "almeno {}";
        LARGEST = "What takes the most space", "Cosa occupa più spazio";
        MORE = "Show more", "Mostra altri";
        LESS = "Show less", "Mostra meno";
        HIDDEN_LINE = "Size of hidden files in the preview", "Dimensione dei file nascosti nell’anteprima";
        HIDDEN_LINE_WHY = "While they are not shown, they are one line without names under “What takes the most space”. The size of the folder always includes them.",
            "Finché non sono mostrati, sono una sola riga senza nomi in “Cosa occupa più spazio”. La dimensione della cartella li comprende sempre.";
        SWITCH = "Folder sizes", "Dimensioni delle cartelle";
        WHY = "Adds up what is in a folder when you select it or rest the mouse on it, while the disk has nothing else to do.",
            "Somma il contenuto di una cartella quando la selezioni o ci fermi sopra il mouse, mentre il disco non ha altro da fare.";
        BARS = "Size bars in the preview", "Barre delle dimensioni nell’anteprima";
        BARS_WHY = "Compares what is under “What takes the most space” with the largest one.", "Confronta gli elementi in “Cosa occupa più spazio” con il più grande.";
    }
}

/// The pane with the preview.
pub mod preview {
    use super::Text;
    words! {
        DAMAGED = "This file can't be shown. It may be damaged.", "Impossibile mostrare questo file. Potrebbe essere danneggiato.";
        PASSWORD = "This PDF is protected with a password.", "Questo PDF è protetto da una password.";
        UNKNOWN = "Windows can't show this kind of file.", "Windows non può mostrare questo tipo di file.";
        TOO_LARGE = "This file is too large to be shown here.", "Questo file è troppo grande per essere mostrato qui.";
        ONLINE = "This file is only online. Opening it downloads it.", "Questo file è solo online. Aprendolo viene scaricato.";
        UNREADABLE = "This file can't be read.", "Impossibile leggere questo file.";
        SILENT = "This PC has nothing to play sound with.", "Questo PC non ha niente con cui riprodurre i suoni.";
        /// With what it is made with, such as "DTS".
        LACKS = "Windows on this PC has nothing to play {} with.", "Windows su questo PC non ha niente con cui riprodurre {}.";
        SOUND = "Sound", "Audio";
        MUTE = "Windows can't play it", "Windows non può riprodurlo";
        MUTE_OF = "Windows can't play it ({})", "Windows non può riprodurlo ({})";
        EMPTY = "This file is empty.", "Questo file è vuoto.";
        START_ONLY = "Only the start of this file is shown.", "È mostrato solo l’inizio di questo file.";
        TYPES = "Types", "Tipi";
        /// Of a video or sound.
        DURATION = "Duration", "Durata";
        /// Of a document.
        LENGTH = "Length", "Lunghezza";
        ONE_PAGE = "1 page", "1 pagina";
        PAGES = "{} pages", "{} pagine";
    }
}

/// What a pane says when it has no files to show, and the search.
pub mod pane {
    use super::Text;
    words! {
        NO_WINDOW = "The window could not be opened.\n\n{}", "Impossibile aprire la finestra.\n\n{}";
        EMPTY = "This folder is empty", "Questa cartella è vuota";
        EMPTY_HOW = "Drag files here, paste them with Ctrl+V, or start with a new folder.",
            "Trascina qui dei file, incollali con Ctrl+V o inizia con una nuova cartella.";
        NO_DRIVES = "No drive was found", "Nessuna unità trovata";
        DENIED = "You are not allowed to open this folder", "Non hai il permesso di aprire questa cartella";
        DENIED_WHY = "Windows keeps “{}” for itself or for someone else. Nothing is wrong with your files.",
            "Windows riserva “{}” a sé o a qualcun altro. I tuoi file non hanno alcun problema.";
        GONE = "This folder is not here anymore", "Questa cartella non è più qui";
        GONE_WHY = "“{}” was moved, renamed or deleted.", "“{}” è stata spostata, rinominata o eliminata.";
        NOT_READY = "This drive is empty or not ready", "Questa unità è vuota o non è pronta";
        NOT_READY_WHY = "Put something in it, then try again.", "Inserisci un supporto, poi riprova.";
        FAILED = "This folder could not be opened", "Impossibile aprire questa cartella";
        FAILED_WHY = "Windows says: {}", "Windows dice: {}";
        /// The folder comes first in both.
        NOTHING_IN = "Nothing in {} is called “{}”", "In {} niente si chiama “{}”";
        SPELLING = "Check the spelling, or look for only a part of the name.", "Controlla come è scritto o cerca solo una parte del nome.";
        WIDER = "Check the spelling, or search the folders in it too.", "Controlla come è scritto o cerca anche nelle sottocartelle.";
        /// The words, and the folder.
        RESULTS = "“{}” in {}", "“{}” in {}";
        GO_UP = "Go up one folder", "Vai alla cartella superiore";
        GO_HOME = "Go to Home", "Vai a Home";
        TRY_AGAIN = "Try again", "Riprova";
        SEARCH_BELOW = "Search the subfolders", "Cerca nelle sottocartelle";
        ENTER_HINT = "Enter searches the subfolders.", "Invio cerca nelle sottocartelle.";
        SUBFOLDERS = "Subfolders", "Sottocartelle";
        ONLY_HERE = "This folder", "Questa cartella";
        STOP = "Stop", "Interrompi";
        FOLDER_GONE = "“{}” is no longer there. This is the nearest folder above it.",
            "“{}” non c’è più. Questa è la cartella superiore più vicina.";
        TIP_DENIED = "You don't have permission to open this folder.", "Non hai il permesso di aprire questa cartella.";
        TIP_GONE = "This folder doesn't exist.", "Questa cartella non esiste.";
        TIP_NOT_READY = "This drive is empty or not ready.", "Questa unità è vuota o non è pronta.";
        TIP_FAILED = "This folder can't be opened: {}", "Impossibile aprire questa cartella: {}";
    }
}

/// Order and view of folders.
pub mod view {
    use super::Text;
    words! {
        AS_GRID = "a grid", "griglia";
        AS_LIST = "a list", "elenco";
        TITLE = "Show the subfolders as {} too?", "Mostrare anche le sottocartelle come {}?";
        /// The number comes before the name in all of these.
        ONE = "This changes {} folder inside “{}”, at every level. Its order stays as it is.",
            "Cambia {} cartella dentro “{}”, a ogni livello. Il suo ordine resta com’è.";
        MANY = "This changes {} folders inside “{}”, at every level. Their order stays as it is.",
            "Cambia {} cartelle dentro “{}”, a ogni livello. Il loro ordine resta com’è.";
        ALL_INSIDE = "This changes all folders inside “{}”, at every level. Their order stays as it is.",
            "Cambia tutte le cartelle dentro “{}”, a ogni livello. Il loro ordine resta com’è.";
        YES = "Change subfolders", "Cambia sottocartelle";
        NO = "Only this folder", "Solo questa cartella";
        NONE = "There are no folders inside “{}”.", "Dentro “{}” non ci sono cartelle.";
        /// The folder, and the view.
        ALREADY = "The folders inside “{}” already show as {}.", "Le cartelle dentro “{}” sono già mostrate come {}.";
        /// The number, and the view.
        DONE_ONE = "{} subfolder now shows as {}.", "{} sottocartella ora è mostrata come {}.";
        DONE_MANY = "{} subfolders now show as {}.", "{} sottocartelle ora sono mostrate come {}.";
        DONE_ALL = "All subfolders now show as {}.", "Tutte le sottocartelle ora sono mostrate come {}.";
        ALL_FOLLOW = "All folders follow the settings again.", "Tutte le cartelle seguono di nuovo le impostazioni.";
        SIZE_TITLE = "Use the size {} for the subfolders too?", "Usare la dimensione {} anche per le sottocartelle?";
        /// The number comes before the name in all of these.
        SIZE_ONE = "This changes {} folder inside “{}”, at every level.", "Cambia {} cartella dentro “{}”, a ogni livello.";
        SIZE_MANY = "This changes {} folders inside “{}”, at every level.", "Cambia {} cartelle dentro “{}”, a ogni livello.";
        SIZE_ALL_INSIDE = "This changes all folders inside “{}”, at every level.", "Cambia tutte le cartelle dentro “{}”, a ogni livello.";
        /// The folder, and the size.
        SIZE_ALREADY = "The folders inside “{}” already have the size {}.", "Le cartelle dentro “{}” hanno già la dimensione {}.";
        /// The number, and the size.
        SIZE_DONE_ONE = "{} subfolder now has the size {}.", "{} sottocartella ora ha la dimensione {}.";
        SIZE_DONE_MANY = "{} subfolders now have the size {}.", "{} sottocartelle ora hanno la dimensione {}.";
        SIZE_DONE_ALL = "All subfolders now have the size {}.", "Tutte le sottocartelle ora hanno la dimensione {}.";
        /// The size, for the grid or for the list.
        SIZE_GRID_EVERYWHERE = "All folders now have the size {} in the grid.", "Tutte le cartelle ora hanno la dimensione {} nella griglia.";
        SIZE_LIST_EVERYWHERE = "All folders now have the size {} in the list.", "Tutte le cartelle ora hanno la dimensione {} nell’elenco.";
        SIZE_FOLLOWS = "The size follows the settings again.", "La dimensione segue di nuovo le impostazioni.";
        FOLLOWS = "This folder has the standard view again.", "Questa cartella ha di nuovo la vista standard.";
    }
}

/// What is said about changing files. Every one of them must say exactly the same in each language.
pub mod files {
    use super::Text;
    words! {
        MOVED_ONE = "1 item moved.", "1 elemento spostato.";
        MOVED = "{} items moved.", "{} elementi spostati.";
        COPIED_ONE = "1 item copied.", "1 elemento copiato.";
        COPIED = "{} items copied.", "{} elementi copiati.";
        BINNED_ONE = "1 item moved to the Recycle Bin.", "1 elemento spostato nel Cestino.";
        BINNED = "{} items moved to the Recycle Bin.", "{} elementi spostati nel Cestino.";
        RENAMED = "Renamed to “{}”.", "Rinominato in “{}”.";
        GONE = "“{}” is no longer there. Nothing was done.", "“{}” non c’è più. Non è stato fatto niente.";
        CHANGED = "“{}” has changed meanwhile. Nothing was done.", "“{}” nel frattempo è cambiato. Non è stato fatto niente.";
        NOT_EXACT = "“{}” has a name that Windows cannot handle exactly. To be safe, nothing was done.",
            "“{}” ha un nome che Windows non può gestire esattamente. Per sicurezza non è stato fatto niente.";
        ENDS_INEXACTLY = "The name “{}” ends with a dot or a space, and Windows would take another file for it. Nothing was done. Rename it first, with F2.",
            "Il nome “{}” finisce con un punto o uno spazio, e Windows lo scambierebbe per un altro file. Non è stato fatto niente. Prima rinominalo, con F2.";
        NOT_FOUND = "Windows finds something else at “{}”. To be safe, nothing was done.",
            "Windows trova qualcos’altro al posto di “{}”. Per sicurezza non è stato fatto niente.";
        DRIVE_STAYS = "“{}” is a whole drive, so it stays as it is.", "“{}” è un’unità intera, quindi resta com’è.";
        PROTECTED = "“{}” is one of the usual folders of Windows, so it stays as it is.",
            "“{}” è una delle cartelle abituali di Windows, quindi resta com’è.";
        LIES_IN = "“{}” stays as it is, because it lies in the folder of Windows: {}",
            "“{}” resta com’è, perché si trova nella cartella di Windows: {}";
        /// What is asked before something changes there. One of the short questions below follows, or the one about deleting permanently.
        IN_PROGRAMS_ONE = "“{}” is in {}\n\nInstalled programs are better removed in the settings of Windows. Otherwise parts of them stay behind.",
            "“{}” si trova in {}\n\nÈ meglio rimuovere i programmi installati dalle impostazioni di Windows. Altrimenti ne restano delle parti.";
        IN_PROGRAMS_MANY = "“{}” and other items are in {}\n\nInstalled programs are better removed in the settings of Windows. Otherwise parts of them stay behind.",
            "“{}” e altri elementi si trovano in {}\n\nÈ meglio rimuovere i programmi installati dalle impostazioni di Windows. Altrimenti ne restano delle parti.";
        PROGRAMS_DELETE = "Delete all the same?", "Eliminare lo stesso?";
        PROGRAMS_MOVE = "Move all the same?", "Spostare lo stesso?";
        PROGRAMS_RENAME = "Rename all the same?", "Rinominare lo stesso?";
        HOLDS = "“{}” stays as it is, because one of the usual folders of Windows lies in it: {}",
            "“{}” resta com’è, perché contiene una delle cartelle abituali di Windows: {}";
        INTO_ITSELF = "“{}” cannot be put into itself. Nothing was done.", "“{}” non può essere messo dentro se stesso. Non è stato fatto niente.";
        LINK = "“{}” only leads to a folder somewhere else. Such links can be renamed, deleted or moved on the same drive, but not copied. Nothing was done.",
            "“{}” porta solo a una cartella che si trova altrove. Questi collegamenti si possono rinominare, eliminare o spostare sulla stessa unità, ma non copiare. Non è stato fatto niente.";
        LINK_INSIDE = "“{}” is or contains a link to somewhere else, which Windows would lose on the way to another drive. Copying works. Nothing was done.",
            "“{}” è o contiene un collegamento a un altro posto, che Windows perderebbe nel passaggio a un’altra unità. La copia funziona. Non è stato fatto niente.";
        NO_FOLDER = "The folder to put it in is no longer there. Nothing was done.", "La cartella di destinazione non c’è più. Non è stato fatto niente.";
        NO_FILES = "There is nothing on the clipboard that can be pasted here.", "Negli Appunti non c’è niente che si possa incollare qui.";
        /// Names of files that were pasted, with the date and the time.
        PICTURE_OF = "Picture {}", "Immagine {}";
        TEXT_OF = "Text {}", "Testo {}";
        ALREADY_HERE = "It is already in this folder.", "È già in questa cartella.";
        FAILED = "Windows could not do this: {}", "Windows non ha potuto farlo: {}";
        NOT_DONE = "Nothing was done.", "Non è stato fatto niente.";
        FOR_GOOD = "Deleted permanently: {} of {} items. The others are in the Recycle Bin.",
            "Eliminati definitivamente: {} elementi su {}. Gli altri sono nel Cestino.";
        REST_STAYED = "{} of {} items were deleted. The others stay as they are: one of them has changed meanwhile, or Windows could not delete it.",
            "Eliminati {} elementi su {}. Gli altri restano come sono: uno di loro nel frattempo è cambiato, o Windows non ha potuto eliminarlo.";
        /// The title of the questions below.
        DESTROY = "Delete permanently", "Elimina definitivamente";
        DESTROY_ONE = "Delete “{}” permanently?\n\nIt will not go to the Recycle Bin and cannot be brought back.",
            "Eliminare definitivamente “{}”?\n\nNon andrà nel Cestino e non si potrà recuperare.";
        DESTROY_MANY = "Delete these {} items permanently?\n\nThey will not go to the Recycle Bin and cannot be brought back.",
            "Eliminare definitivamente questi {} elementi?\n\nNon andranno nel Cestino e non si potranno recuperare.";
        NO_BIN_ONE = "“{}” cannot go to the Recycle Bin: there is none for this place, or it is too small.\n\nDelete it permanently instead? It cannot be brought back.",
            "“{}” non può andare nel Cestino: per questa posizione non c’è, o è troppo piccolo.\n\nEliminarlo invece definitivamente? Non si potrà recuperare.";
        NO_BIN_MANY = "{} items cannot go to the Recycle Bin: there is none for this place, or it is too small.\n\nDelete them permanently instead? They cannot be brought back.",
            "{} elementi non possono andare nel Cestino: per questa posizione non c’è, o è troppo piccolo.\n\nEliminarli invece definitivamente? Non si potranno recuperare.";
        NEVER_DESTROYED = "Deleting permanently cannot be undone.", "L’eliminazione definitiva non si può annullare.";
        NEVER_REPLACED = "This cannot be undone here, because files were replaced or folders merged.",
            "Qui non si può annullare, perché dei file sono stati sostituiti o delle cartelle unite.";
        NEVER_UNKNOWN = "This cannot be undone here.", "Qui non si può annullare.";
        UNDO_CHANGED = "“{}” has changed or is no longer there, so nothing was undone.", "“{}” è cambiato o non c’è più, quindi non è stato annullato niente.";
        UNDO_EMPTIED = "“{}” is no longer in the Recycle Bin, so it cannot be brought back.", "“{}” non è più nel Cestino, quindi non si può recuperare.";
        IN_BIN = "“{}” is in the Recycle Bin already. Nothing was done.", "“{}” è già nel Cestino. Non è stato fatto niente.";
        INTO_BIN = "Nothing can be put here. Deleting something moves it to the Recycle Bin.",
            "Qui non si può mettere niente. Quando si elimina qualcosa, va nel Cestino.";
        NOT_IN_BIN = "“{}” is not in your Recycle Bin. Nothing was done.", "“{}” non è nel tuo Cestino. Non è stato fatto niente.";
        NO_NOTE = "Windows does not say where “{}” was, so it cannot be restored here. Nothing was done.",
            "Windows non dice dove si trovava “{}”, quindi qui non si può ripristinare. Non è stato fatto niente.";
        NO_WAY_BACK = "The folder {} is not there and cannot be made again. Nothing was restored.",
            "La cartella {} non c’è e non si può ricreare. Non è stato ripristinato niente.";
        TAKEN_ONE = "There is another “{}” in its place now.\n\nRestore this one beside it, with a number in its name? Nothing is replaced.",
            "Al suo posto ora c’è un altro “{}”.\n\nRipristinarlo accanto, con un numero nel nome? Non viene sostituito niente.";
        TAKEN_MANY = "In the place of {} of these items there are others with the same name now.\n\nRestore them beside those, with a number in their names? Nothing is replaced.",
            "Al posto di {} di questi elementi ora ce ne sono altri con lo stesso nome.\n\nRipristinarli accanto, con un numero nel nome? Non viene sostituito niente.";
        RESTORED_ONE = "1 item restored.", "1 elemento ripristinato.";
        RESTORED = "{} items restored.", "{} elementi ripristinati.";
        PURGE_ONE = "Delete “{}” permanently?\n\n{} will be gone for good and cannot be brought back.",
            "Eliminare definitivamente “{}”?\n\n{} spariranno per sempre e non si potranno recuperare.";
        PURGE_MANY = "Delete these {} items permanently?\n\n{} in all will be gone for good and cannot be brought back.",
            "Eliminare definitivamente questi {} elementi?\n\nIn tutto {}: spariranno per sempre e non si potranno recuperare.";
        /// The title of the two questions below.
        EMPTY = "Empty the Recycle Bin", "Svuota il Cestino";
        EMPTY_ONE = "Delete what is in the Recycle Bin permanently?\n\n1 item of {} will be gone for good and cannot be brought back.",
            "Eliminare definitivamente il contenuto del Cestino?\n\n1 elemento di {} sparirà per sempre e non si potrà recuperare.";
        EMPTY_MANY = "Delete everything in the Recycle Bin permanently?\n\n{} items of {} in all will be gone for good and cannot be brought back.",
            "Eliminare definitivamente tutto il contenuto del Cestino?\n\n{} elementi, in tutto {}, spariranno per sempre e non si potranno recuperare.";
        EMPTY_CHANGED = "Something in the Recycle Bin has changed meanwhile. Nothing was deleted.", "Nel frattempo qualcosa nel Cestino è cambiato. Non è stato eliminato niente.";
        EMPTY_ALREADY = "There is nothing in the Recycle Bin.", "Nel Cestino non c’è niente.";
        EMPTY_UNKNOWN = "Windows does not say what is in the Recycle Bin. Nothing was deleted.", "Windows non dice che cosa c’è nel Cestino. Non è stato eliminato niente.";
        EMPTIED = "The Recycle Bin is empty now.", "Ora il Cestino è vuoto.";
        EMPTIED_SOME = "{} of {} items are still in the Recycle Bin: Windows did not delete them.", "{} elementi su {} sono ancora nel Cestino: Windows non li ha eliminati.";
        UNDO_TAKEN = "There is something else at “{}” now, so nothing was undone.", "Al posto di “{}” ora c’è qualcos’altro, quindi non è stato annullato niente.";
        UNDO_NO_FOLDER = "The folder of “{}” is no longer there, so nothing was undone.", "La cartella di “{}” non c’è più, quindi non è stato annullato niente.";
        UNDO_COPY = "Delete the copy “{}” permanently?\n\nIt cannot go to the Recycle Bin: there is none for this place, or it is too small. The copy cannot be brought back.",
            "Eliminare definitivamente la copia “{}”?\n\nNon può andare nel Cestino: per questa posizione non c’è, o è troppo piccolo. La copia non si potrà recuperare.";
        UNDO_COPIES = "Delete these {} copies permanently?\n\nThey cannot go to the Recycle Bin: there is none for this place, or it is too small. The copies cannot be brought back.",
            "Eliminare definitivamente queste {} copie?\n\nNon possono andare nel Cestino: per questa posizione non c’è, o è troppo piccolo. Le copie non si potranno recuperare.";
        UNDO_FOLDER = "Delete the new folder “{}” permanently?\n\nIt cannot go to the Recycle Bin: there is none for this place. The folder cannot be brought back.",
            "Eliminare definitivamente la nuova cartella “{}”?\n\nNon può andare nel Cestino: per questa posizione non c’è. La cartella non si potrà recuperare.";
        /// The file is called like the second one, and the third is for what other programs have.
        TEXT = "Text document", "Documento di testo";
        NEW_TEXT = "New text document", "Nuovo documento di testo";
        NEW_OF = "New {}", "Nuovo {}";
        NOT_MADE = "“{}” could not be made. Windows says: {}", "Non è stato possibile creare “{}”. Windows dice: {}";
        ENCLOSED_ONE = "1 item is in a new folder now.", "Ora 1 elemento è in una nuova cartella.";
        ENCLOSED = "{} items are in a new folder now.", "Ora {} elementi sono in una nuova cartella.";
        UNBLOCKED_ONE = "1 file is unblocked. Windows no longer treats it as one from the internet.", "1 file sbloccato. Windows non lo considera più proveniente da Internet.";
        UNBLOCKED = "{} files are unblocked. Windows no longer treats them as files from the internet.", "{} file sbloccati. Windows non li considera più provenienti da Internet.";
        NO_MARK = "Nothing is blocked any more.", "Non c’è più niente di bloccato.";
        NOT_UNBLOCKED = "“{}” could not be unblocked. Windows says: {}", "Non è stato possibile sbloccare “{}”. Windows dice: {}";
        NOT_UNBLOCKED_ALL = "{} of {} files could not be unblocked. Windows says: {}", "Non è stato possibile sbloccare {} file su {}. Windows dice: {}";
        NOT_MARKED = "“{}” could not be blocked again. Windows says: {}", "Non è stato possibile bloccare di nuovo “{}”. Windows dice: {}";
        WITH_PROGRAMS = "“{}” lies in a folder of programs, so whether it is hidden is not changed here: {}",
            "“{}” si trova in una cartella di programmi, quindi qui non si cambia se è nascosto: {}";
        HIDDEN_ONE = "1 item is hidden now. Ctrl+H shows hidden items or puts them out of sight.", "Ora 1 elemento è nascosto. Ctrl+H mostra o toglie dalla vista gli elementi nascosti.";
        HIDDEN = "{} items are hidden now. Ctrl+H shows hidden items or puts them out of sight.", "Ora {} elementi sono nascosti. Ctrl+H mostra o toglie dalla vista gli elementi nascosti.";
        SHOWN_ONE = "1 item is no longer hidden.", "1 elemento non è più nascosto.";
        SHOWN = "{} items are no longer hidden.", "{} elementi non sono più nascosti.";
        /// Two answers, and the question before them.
        ONLY_FOLDER = "Only the folder", "Solo la cartella";
        ONLY_CHOSEN = "Only the selection", "Solo la selezione";
        INSIDE_TOO = "Everything inside too", "Anche tutto il contenuto";
        HIDE_INSIDE = "“{}” is not empty. Should only the folder be hidden, or everything inside too?", "“{}” non è vuota. Nascondere solo la cartella o anche tutto il contenuto?";
        HIDE_INSIDE_MANY = "There are folders in the selection that are not empty. Should only what is selected be hidden, or everything inside the folders too?",
            "Nella selezione ci sono cartelle non vuote. Nascondere solo gli elementi selezionati o anche tutto il contenuto delle cartelle?";
        SHOW_INSIDE = "There are hidden items in “{}” too. Should only the folder be shown again, or everything inside too?", "Anche in “{}” ci sono elementi nascosti. Mostrare di nuovo solo la cartella o anche tutto il contenuto?";
        SHOW_INSIDE_MANY = "There are hidden items in the selected folders too. Should only what is selected be shown again, or everything inside the folders too?",
            "Anche nelle cartelle selezionate ci sono elementi nascosti. Mostrare di nuovo solo gli elementi selezionati o anche tutto il contenuto delle cartelle?";
        /// What is done already stays, so this is not "Cancel".
        STOP = "Stop", "Interrompi";
        HIDES = "Hiding… {} items so far", "Nascondo… {} elementi finora";
        SHOWS = "Showing again… {} items so far", "Mostro di nuovo… {} elementi finora";
        HIDING_STOPPED = "Stopped. Items hidden so far: {}.", "Interrotto. Elementi nascosti finora: {}.";
        SHOWING_STOPPED = "Stopped. Items shown again so far: {}.", "Interrotto. Elementi mostrati di nuovo finora: {}.";
        OF_WINDOWS = "“{}” belongs to Windows, so whether it is hidden is not changed here.", "“{}” appartiene a Windows, quindi qui non si cambia se è nascosto.";
        NOT_HIDDEN = "“{}” could not be hidden. Windows says: {}", "Non è stato possibile nascondere “{}”. Windows dice: {}";
        NOT_HIDDEN_ALL = "{} of {} items could not be hidden. Windows says: {}", "Non è stato possibile nascondere {} elementi su {}. Windows dice: {}";
        NOT_SHOWN = "“{}” is still hidden. Windows says: {}", "“{}” è ancora nascosto. Windows dice: {}";
        NOT_SHOWN_ALL = "{} of {} items are still hidden. Windows says: {}", "{} elementi su {} sono ancora nascosti. Windows dice: {}";
        UNDO_FILE = "Delete the new file “{}” permanently?\n\nIt cannot go to the Recycle Bin: there is none for this place, or it is too small. The file cannot be brought back.",
            "Eliminare definitivamente il nuovo file “{}”?\n\nNon può andare nel Cestino: per questa posizione non c’è, o è troppo piccolo. Il file non si potrà recuperare.";
        UNDO_NO_BIN = "This place has no Recycle Bin, so nothing more was undone.", "Questa posizione non ha un Cestino, quindi non è stato annullato altro.";
        OTHER_NAME = "Something else had this name, so it is now called “{}”.", "Qualcos’altro aveva questo nome, quindi ora si chiama “{}”.";
    }
}

/// Steps with files: waiting, undoing, and what does not work.
/// Which programs have files or folders in use.
pub mod busy {
    use super::Text;
    words! {
        /// The row of the menu, and the button of a message.
        WHO = "Who is using it?", "Chi lo sta usando?";
        WHO_MANY = "Who is using them?", "Chi li sta usando?";
        TITLE = "Who is using “{}”?", "Chi sta usando “{}”?";
        TITLE_MANY = "Who is using these {} items?", "Chi sta usando questi {} elementi?";
        LOOKING = "Looking…", "Ricerca in corso…";
        NOBODY = "No program is using it.", "Nessun programma lo sta usando.";
        NOBODY_MANY = "No program is using them.", "Nessun programma li sta usando.";
        NOBODY_SEEN = "No program was found.", "Non è stato trovato nessun programma.";
        /// What of the files a program has in use.
        USES = "Uses “{}”", "Usa “{}”";
        USES_TWO = "Uses “{}” and 1 more", "Usa “{}” e 1 altro";
        USES_MORE = "Uses “{}” and {} more", "Usa “{}” e altri {}";
        RUNS = "Runs from “{}”", "È avviato da “{}”";
        OF_WINDOWS = "Part of Windows", "Fa parte di Windows";
        NO_WINDOW = "Has no window", "Non ha finestre";
        GO = "Go to its window", "Vai alla finestra";
        END = "Close", "Chiudi";
        ASKED = "It was asked to close. It may still ask you something.", "È stata chiesta la chiusura. Potrebbe ancora chiederti qualcosa.";
        REFUSED = "Windows does not let Comet close it.", "Windows non permette a Comet di chiuderlo.";
        GONE = "Its window is no longer there.", "La sua finestra non c’è più.";
        AGAIN = "Look again", "Cerca di nuovo";
        /// Below the list.
        NOT_ALL = "There is a lot in it. Only the first {} items were looked at.", "Contiene molti elementi. Sono stati controllati solo i primi {}.";
        NOT_TOLD = "Windows does not say who is using some of it ({}).", "Per alcuni elementi Windows non dice chi li usa ({}).";
        NOT_TOLD_HERE = "Windows does not say who is using something here.", "Per questa posizione Windows non dice chi sta usando gli elementi.";
        UNKNOWN = "A program (number {})", "Un programma (numero {})";
        /// Added to a message after something failed.
        IN_USE = "{} is using “{}”.", "{} sta usando “{}”.";
    }
}

/// The right-click menus.
pub mod menus {
    use super::Text;
    words! {
        SHARE = "Share", "Condividi";
        SHARE_FAILED = "Windows could not share this: {}", "Windows non ha potuto condividerlo: {}";
        SHARE_NOT = "Sharing is not available on this PC.", "La condivisione non è disponibile su questo PC.";
        OPEN_TAB = "Open in new tab", "Apri in una nuova scheda";
        OPEN_OTHER = "Open in the other pane", "Apri nell’altro riquadro";
        OPEN_WITH = "Open with", "Apri con";
        OTHER_PROGRAM = "Another program…", "Un altro programma…";
        ADMIN = "Run as administrator", "Esegui come amministratore";
        EJECT = "Eject", "Rimuovi";
        SHOW_IN = "Show in its folder", "Mostra nella sua cartella";
        COPY_PATH = "Copy as path", "Copia come percorso";
        ORDER_BY = "Order by", "Ordina per";
        FROM_OTHERS = "From other programs", "Da altri programmi";
        MORE_PROGRAMS = "More programs", "Altri programmi";
        CHOOSE = "Choose what is shown…", "Scegli cosa mostrare…";
        PROPERTIES = "Properties", "Proprietà";
        UNBLOCK = "Unblock", "Sblocca";
        UNBLOCK_ONE = "Unblock 1 file", "Sblocca 1 file";
        UNBLOCK_MORE = "Unblock {} files", "Sblocca {} file";
        ENCLOSE = "Put in a new folder", "Metti in una nuova cartella";
        HIDE = "Hide", "Nascondi";
        HIDE_ONE = "Hide 1 item", "Nascondi 1 elemento";
        HIDE_MORE = "Hide {} items", "Nascondi {} elementi";
        SHOW_AGAIN = "Show again", "Non nascondere più";
        SHOW_ONE = "Show 1 item again", "Non nascondere più 1 elemento";
        SHOW_MORE = "Show {} items again", "Non nascondere più {} elementi";
        WHOLE = "Menu of Windows", "Menu di Windows";
        ASKING = "Asking the programs…", "Richiesta ai programmi…";
        NONE = "Nothing for this", "Niente per questo";
        CLOSE_OTHERS = "Close the other tabs", "Chiudi le altre schede";
        NOT_THERE = "Windows does not have this for what is selected.", "Windows non lo prevede per gli elementi selezionati.";
        NO_ANSWER = "The process for other programs ended before this began, so nothing was done. Please try again.",
            "Il processo per gli altri programmi si è chiuso prima di iniziare, quindi non è stato fatto niente. Riprova.";
        SLOW = "Windows has not answered yet. This can still begin.", "Windows non ha ancora risposto. Può ancora iniziare.";
    }
}

pub mod works {
    use super::Text;
    words! {
        UNDONE = "Undone.", "Annullato.";
        DONE_AGAIN = "Done again.", "Ripetuto.";
        HOME_ITEMS = "The Home page only shows where things are. Ctrl+D takes off a favourite.",
            "La pagina Home mostra solo dove si trovano le cose. Ctrl+D toglie un preferito.";
        DRIVE_ITEMS = "Drives cannot be changed here.", "Qui non si possono modificare le unità.";
        NOT_HERE = "This only works in a folder.", "Funziona solo in una cartella.";
        ONE_NAME = "Only one item at a time can be renamed.", "Si può rinominare un solo elemento alla volta.";
        TOO_MANY = "At most 15 files can be opened at once.", "Si possono aprire al massimo 15 file alla volta.";
        NOTHING_TO_UNDO = "There is nothing to undo.", "Non c’è niente da annullare.";
        NOTHING_TO_REDO = "There is nothing to do again.", "Non c’è niente da ripetere.";
        CHANGED = "What this was for has changed in that moment, so nothing was done. Please try again.",
            "Gli elementi interessati sono cambiati proprio in quel momento, quindi non è stato fatto niente. Riprova.";
        WAIT = "Something is still being done. This works when that is finished.", "Un’operazione è ancora in corso. Funzionerà quando sarà finita.";
        WAITS_ONE = "This starts when the operation before it is finished. Esc cancels it.",
            "Inizia quando finisce l’operazione precedente. Esc la annulla.";
        WAITS_MANY = "Several operations wait until those before them are finished. Esc cancels the last one.",
            "Più operazioni aspettano che finiscano quelle precedenti. Esc annulla l’ultima.";
        CANCELLED = "The operation that was waiting is cancelled. It has changed nothing.",
            "L’operazione in attesa è stata annullata. Non ha cambiato niente.";
        AGAIN_UNDO = "Press Ctrl+Z to try again.", "Premi Ctrl+Z per riprovare.";
        AGAIN_REDO = "Press Ctrl+Y to try again.", "Premi Ctrl+Y per riprovare.";
        GIVEN_UP_UNDO = "It did not work three times, so the next Ctrl+Z is for the step before it.",
            "Non ha funzionato per tre volte, quindi il prossimo Ctrl+Z vale per il passaggio precedente.";
        GIVEN_UP_REDO = "It did not work three times, so the next Ctrl+Y is for the step after it.",
            "Non ha funzionato per tre volte, quindi il prossimo Ctrl+Y vale per il passaggio successivo.";
        CLOSES_LATER = "Files are still being changed. The window closes when that is finished.",
            "Alcuni file sono ancora in fase di modifica. La finestra si chiuderà alla fine.";
        SHUTDOWN = "Files are still being copied, moved or deleted.", "Alcuni file sono ancora in fase di copia, spostamento o eliminazione.";
        MENU_ENDS_INEXACTLY = "The name “{}” ends with a dot or a space, so there is no menu for it. Rename it first, with F2.",
            "Il nome “{}” finisce con un punto o uno spazio, quindi non ha un menu. Prima rinominalo, con F2.";
        MENU_NOT_EXACT = "“{}” has a name that Windows cannot handle exactly, so there is no menu for it.",
            "“{}” ha un nome che Windows non può gestire esattamente, quindi non ha un menu.";
        COPY_BUSY = "Another program is using the clipboard, so nothing was copied. Please try again.",
            "Un altro programma sta usando gli Appunti, quindi non è stato copiato niente. Riprova.";
        PASTE_BUSY = "Another program is using the clipboard, so nothing was pasted. Please try again.",
            "Un altro programma sta usando gli Appunti, quindi non è stato incollato niente. Riprova.";
        COPY_NEWER = "Something else was put on the clipboard in the same moment, so nothing was copied.",
            "Nello stesso momento è stato messo altro negli Appunti, quindi non è stato copiato niente.";
        PASTE_NEWER = "Something else was put on the clipboard in the same moment, so nothing was pasted.",
            "Nello stesso momento è stato messo altro negli Appunti, quindi non è stato incollato niente.";
        REFUSED = "Windows could not put this on the clipboard, so nothing was copied.",
            "Windows non ha potuto metterlo negli Appunti, quindi non è stato copiato niente.";
        TOO_LATE = "The clipboard was in use for a moment. You went on typing, so nothing was pasted. Please try again.",
            "Gli Appunti sono stati occupati per un momento. Hai continuato a scrivere, quindi non è stato incollato niente. Riprova.";
    }
}

/// Compressing and extracting.
pub mod archives {
    use super::Text;
    words! {
        COMPRESS_TO = "Compress to", "Comprimi in";
        COMPRESS = "Compress", "Comprimi";
        EXTRACT = "Extract", "Estrai";
        ZIP = "ZIP file", "File ZIP";
        SEVEN = "7z file", "File 7z";
        TAR = "TAR file", "File TAR";
        HERE = "Extract here", "Estrai qui";
        OWN = "Extract to “{}”", "Estrai in “{}”";
        EACH = "Extract each to its own folder", "Estrai ognuno nella sua cartella";
        MORE = "More options…", "Altre opzioni…";
        // The window with options.
        COMPRESS_WHAT = "Compress {}", "Comprimi {}";
        EXTRACT_WHAT = "Extract {}", "Estrai {}";
        FORMAT = "Format", "Formato";
        STRENGTH = "Compression", "Compressione";
        FASTEST = "Fastest", "Più veloce";
        NORMAL = "Normal", "Normale";
        SMALLEST = "Smallest", "Più piccolo";
        ZIP_ABOUT = "Opens everywhere.", "Si apre ovunque.";
        SEVEN_ABOUT = "Usually smaller. Others need a program such as 7-Zip to open it.",
            "Di solito più piccolo. Per aprirlo serve un programma come 7-Zip.";
        TAR_ABOUT = "Only puts everything into one file, without making it smaller.",
            "Riunisce tutto in un solo file, senza renderlo più piccolo.";
        LONGER = "This strength takes longer, sometimes many times as long, and often saves only little.",
            "Questo livello richiede più tempo, a volte molte volte tanto, e spesso fa risparmiare poco.";
        EXTRACT_TO = "Extract to", "Estrai in";
        THIS_FOLDER = "The folder it is in now", "La cartella in cui si trova";
        IN_FOLDER = "Put the files in a new folder", "Metti i file in una nuova cartella";
        AFTERWARDS = "Show the files when finished", "Mostra i file alla fine";
        // While it goes on.
        PACKS = "Compressing to “{}”. Esc cancels it.", "Compressione in “{}”. Esc la annulla.";
        PACKS_AT = "Compressing to “{}”: {} %. Esc cancels it.", "Compressione in “{}”: {} %. Esc la annulla.";
        UNPACKS = "Extracting {}. Esc cancels it.", "Estrazione di {}. Esc la annulla.";
        UNPACKS_AT = "Extracting {}: {} %. Esc cancels it.", "Estrazione di {}: {} %. Esc la annulla.";
        UNPACKS_SIZE = "Extracting {}: {} so far. Esc cancels it.", "Estrazione di {}: finora {}. Esc la annulla.";
        CANCELLED = "Cancelled. Nothing was changed.", "Annullato. Non è stato cambiato niente.";
        // Afterwards.
        PACKED = "{} compressed to “{}”.", "Compressione di {} in “{}” completata.";
        UNPACKED = "{} extracted to “{}”.", "Estrazione di {} in “{}” completata.";
        LINK_LEFT = "1 link to somewhere else was left out.", "Un collegamento a un altro posto non è stato incluso.";
        LINKS_LEFT = "{} links to somewhere else were left out.", "{} collegamenti ad altri posti non sono stati inclusi.";
        OUTSIDE_ONE = "1 item was left out, because its path leads out of the folder.",
            "Un elemento è stato saltato, perché il suo percorso porta fuori dalla cartella.";
        OUTSIDE = "{} items were left out, because their paths lead out of the folder.",
            "{} elementi sono stati saltati, perché i loro percorsi portano fuori dalla cartella.";
        RENAMED_ONE = "1 name was changed: Windows cannot have it, or it is there twice.",
            "Un nome è stato cambiato: Windows non lo ammette, o c’è due volte.";
        RENAMED = "{} names were changed: Windows cannot have them, or they are there twice.",
            "{} nomi sono stati cambiati: Windows non li ammette, o ci sono due volte.";
        // What does not work.
        NOT_THIS = "“{}” was not extracted. {}", "“{}” non è stato estratto. {}";
        DAMAGED = "“{}” is damaged, or it is no archive.", "“{}” è danneggiato, o non è un archivio.";
        PASSWORD = "“{}” has a password. Comet cannot open it. 7-Zip can.", "“{}” ha una password. Comet non può aprirlo. 7-Zip sì.";
        NO_ROOM = "There is not enough free space on this drive.", "Su questa unità non c’è abbastanza spazio libero.";
        NEEDS_SEVEN = "7-Zip is needed for “{}”, and it is not installed.", "Per “{}” serve 7-Zip, che non è installato.";
        UNKNOWN = "“{}” is made in a way that 7-Zip does not know.", "“{}” è fatto in un modo che 7-Zip non conosce.";
        MEMORY = "“{}” needs more memory than this may take.", "“{}” richiede più memoria di quella consentita.";
        UNREAD_ONE = "“{}” cannot be read. Another program may be using it.", "Impossibile leggere “{}”. Forse lo sta usando un altro programma.";
        UNREAD = "“{}” and other files, {} in all, cannot be read. Another program may be using them.",
            "Impossibile leggere “{}” e altri file, {} in tutto. Forse li sta usando un altro programma.";
        CHANGED = "“{}” has changed meanwhile.", "“{}” nel frattempo è cambiato.";
        BAD_NAME = "“{}” has a name that cannot be in an archive.", "“{}” ha un nome che non può stare in un archivio.";
        TWINS = "Several of these are called “{}”, in different folders. Please compress them separately.",
            "Più elementi si chiamano “{}”, in cartelle diverse. Comprimili separatamente.";
        ONLINE = "“{}” is only online and would have to be downloaded first.", "“{}” è solo online e andrebbe prima scaricato.";
        DENIED = "Windows does not allow writing in this folder.", "Windows non permette di scrivere in questa cartella.";
        EMPTY = "There is nothing in it.", "Non contiene niente.";
        ENDED = "The process for it ended.", "Il processo che se ne occupava si è chiuso.";
        NOTHING = "Nothing was changed.", "Non è stato cambiato niente.";
        NOT_ON_DRIVES = "Drives cannot be compressed as a whole.", "Le unità non si possono comprimere per intero.";
    }
}

/// Dragging. `%1` is filled in by Windows with the name of the folder.
/// Installing the program and removing it again.
pub mod installer {
    use super::Text;
    words! {
        INSTALL = "Install Comet {}?", "Installare Comet {}?";
        WHERE = "Only for you, without an administrator, in this folder:\n{}\n\nComet will be in the Start menu. To remove it, use “Installed apps” in the settings of Windows.",
            "Solo per te, senza amministratore, in questa cartella:\n{}\n\nComet sarà nel menu Start. Per rimuoverlo, usa “App installate” nelle impostazioni di Windows.";
        REPLACES = "It takes the place of version {}. Your settings stay as they are.",
            "Prende il posto della versione {}. Le tue impostazioni restano come sono.";
        AGAIN = "Install Comet {} again?", "Installare di nuovo Comet {}?";
        REPAIRS = "This version is installed already. Installing it again repairs it. Your settings stay as they are.",
            "Questa versione è già installata. Installarla di nuovo la ripara. Le tue impostazioni restano come sono.";
        OLDER = "Go back to Comet {}?", "Tornare a Comet {}?";
        NEWER_THERE = "A newer version is installed: {}. The older one may not understand all of your settings.",
            "È installata una versione più recente: {}. Quella più vecchia potrebbe non capire tutte le tue impostazioni.";
        WILL_CLOSE = "Open windows of Comet will be closed.", "Le finestre aperte di Comet verranno chiuse.";
        DO_INSTALL = "Install", "Installa";
        DO_REPLACE = "Go back", "Torna indietro";
        INSTALLED = "Comet {} is installed", "Comet {} è installato";
        IN_MENU = "You find it in the Start menu.", "Lo trovi nel menu Start.";
        NOT_IN_MENU = "It is not in the Start menu. {}\n\nYou find Comet here:\n{}", "Non è nel menu Start. {}\n\nTrovi Comet qui:\n{}";
        MENU_TAKEN = "Another program is there under the same name, and it stays:\n{}", "Lì c’è un altro programma con lo stesso nome, e resta:\n{}";
        MENU_OTHER = "Something else is there under the same name, and it stays.", "Lì c’è già altro con lo stesso nome, e resta.";
        MENU_REFUSED = "Windows did not allow it: {}", "Windows non l’ha permesso: {}";
        OLD_COPY = "Windows now starts this one. The copy you used before is no longer needed, and you can delete it:\n{}",
            "Ora Windows avvia questo. La copia che usavi prima non serve più e puoi eliminarla:\n{}";
        NOT_MOVED = "Windows still starts the copy you used before, so keep it:\n{}\n\nYou can change that in the settings of Comet, under “Windows”.",
            "Windows avvia ancora la copia che usavi prima, quindi conservala:\n{}\n\nPuoi cambiarlo nelle impostazioni di Comet, alla voce “Windows”.";
        KEPT = "The version that was there before has not changed.", "La versione che c’era prima non è cambiata.";
        OPEN = "Open Comet", "Apri Comet";
        CLOSE = "Close", "Chiudi";
        NOT_INSTALLED = "Comet was not installed", "Comet non è stato installato";
        REMOVE = "Remove Comet?", "Rimuovere Comet?";
        REMOVE_WHY = "What was switched on under “Windows” in its settings is put back first. Open windows of Comet will be closed.",
            "Prima viene ripristinato ciò che è stato attivato alla voce “Windows” delle sue impostazioni. Le finestre aperte di Comet verranno chiuse.";
        SETTINGS_TOO = "Delete my settings as well, with favourites and tabs", "Elimina anche le mie impostazioni, con preferiti e schede";
        DO_REMOVE = "Remove", "Rimuovi";
        REMOVED = "Comet is removed", "Comet è stato rimosso";
        SETTINGS_STAY = "Its settings are still here:\n{}", "Le sue impostazioni sono ancora qui:\n{}";
        NOT_REMOVED = "Comet was not removed", "Comet non è stato rimosso";
        STAYS = "Everything is as it was, so you can go on using Comet.", "Tutto è rimasto com’era, quindi puoi continuare a usare Comet.";
        PARTLY_REMOVED = "Comet was not removed completely", "Comet non è stato rimosso del tutto";
        TO_FINISH = "The program itself is gone. To remove the rest, install Comet again and then remove it once more.",
            "Il programma non c’è più. Per rimuovere il resto, installa di nuovo Comet e poi rimuovilo ancora una volta.";
        MENU_RUNS = "Something from the right-click menu is still running", "Qualcosa del menu del tasto destro è ancora in esecuzione";
        MENU_RUNS_WHY = "It belongs to another program that has entries in the menu, and Comet cannot see whether it is still doing something. If you just started something from that menu, such as packing files, wait until it is done. Otherwise you can end it.",
            "Appartiene a un altro programma che ha voci nel menu, e Comet non può vedere se sta ancora facendo qualcosa. Se hai appena avviato qualcosa da quel menu, per esempio la compressione di file, aspetta che finisca. Altrimenti puoi terminarlo.";
        END_IT = "End it", "Termina";
        // What went wrong.
        LINK = "This is a link, and Comet does not follow it here:\n{}", "Questo è un collegamento, e qui Comet non lo segue:\n{}";
        FOREIGN = "There is something here already that was not put there by installing Comet, so it stays:\n{}",
            "Qui c’è già qualcosa che non è stato messo installando Comet, quindi resta:\n{}";
        CANNOT = "{}\n\n{}", "{}\n\n{}";
        ANOTHER = "Comet is being installed or removed already. Look for the other box.", "Un’installazione o una rimozione di Comet è già in corso. Cerca l’altra finestra.";
        NOT_WHOLE = "Not everything arrived here:\n{}", "Qui non è arrivato tutto:\n{}";
        NOT_LISTED = "Windows did not take it into the list of installed apps.", "Windows non l’ha inserito nell’elenco delle app installate.";
        STILL_LISTED = "Its files are gone, but Windows still has it in the list of installed apps.",
            "I suoi file non ci sono più, ma Windows lo tiene ancora nell’elenco delle app installate.";
        NO_PLACE = "Windows does not say where programs belong.", "Windows non dice dove vanno i programmi.";
        STILL_OPEN = "A window of Comet is still open, perhaps because it is changing files. Try again when it is closed.",
            "Una finestra di Comet è ancora aperta, forse perché sta modificando dei file. Riprova quando è chiusa.";
        STILL_PACKING = "Comet is still working on an archive. Try again when that is done.", "Comet sta ancora lavorando a un archivio. Riprova quando ha finito.";
        STILL_MENU = "Something from the right-click menu is still running. Try again later.", "Qualcosa del menu del tasto destro è ancora in esecuzione. Riprova più tardi.";
        STILL_RUNS = "Comet is still running, and Windows did not let it be ended.", "Comet è ancora in esecuzione, e Windows non ha permesso di terminarlo.";
        NOT_THIS = "Windows does not have it in the list of installed apps. A copy from a zip can simply be deleted.",
            "Windows non lo ha nell’elenco delle app installate. Una copia presa da uno zip si può semplicemente eliminare.";
        NOT_GIVEN_BACK = "What was switched on under “Windows” could not be put back, so the program stays.",
            "Non è stato possibile ripristinare ciò che è stato attivato alla voce “Windows”, quindi il programma resta.";
    }
}

pub mod dragging {
    use super::Text;
    words! {
        MOVE_ONE = "Move to %1", "Sposta in %1";
        COPY_ONE = "Copy to %1", "Copia in %1";
        MOVE_MANY = "Move {} items to %1", "Sposta {} elementi in %1";
        COPY_MANY = "Copy {} items to %1", "Copia {} elementi in %1";
        BIN_ONE = "Delete, to the %1", "Elimina, nel %1";
        BIN_MANY = "Delete {} items, to the %1", "Elimina {} elementi, nel %1";
        SURPRISED = "Something else had just come under the mouse, so nothing was done with the files.",
            "Sotto il mouse era appena arrivato qualcos’altro, quindi con i file non è stato fatto niente.";
        ENDS_INEXACTLY = "The name “{}” ends with a dot or a space, so it cannot be dragged. Rename it first, with F2.",
            "Il nome “{}” finisce con un punto o uno spazio, quindi non si può trascinare. Prima rinominalo, con F2.";
        NOT_EXACT = "“{}” has a name that Windows cannot handle exactly, so it cannot be dragged.",
            "“{}” ha un nome che Windows non può gestire esattamente, quindi non si può trascinare.";
        NOT_FOUND = "Windows does not find “{}”, so it cannot be dragged.", "Windows non trova “{}”, quindi non si può trascinare.";
    }
}

/// The page of the Recycle Bin.
pub mod bin {
    use super::Text;
    words! {
        WHERE = "Original location", "Percorso originale";
        DELETED_ON = "Deleted on", "Eliminato il";
        RESTORE = "Restore", "Ripristina";
        RESTORE_TIP = "Put it back where it was", "Rimetti dov’era";
        ITEMS = "What is in the Recycle Bin has to be restored first.", "Quello che è nel Cestino va prima ripristinato.";
        IN_EXPLORER = "Open in Windows Explorer", "Apri in Esplora file";
        RESTORE_ONE = "Restore to %1", "Ripristina in %1";
        RESTORE_MANY = "Restore {} items to %1", "Ripristina {} elementi in %1";
    }
}

/// Why a name does not work.
pub mod names {
    use super::Text;
    words! {
        EMPTY = "A name needs at least one character.", "Un nome deve avere almeno un carattere.";
        CHARACTER = "A name cannot contain any of these: \\ / : * ? \" < > |", "Un nome non può contenere nessuno di questi: \\ / : * ? \" < > |";
        END = "A name cannot end with a dot or a space.", "Un nome non può finire con un punto o uno spazio.";
        START = "A name cannot consist of spaces only.", "Un nome non può essere fatto solo di spazi.";
        RESERVED = "Windows keeps this name for itself.", "Windows riserva questo nome a sé.";
        LONG = "This name is too long: 255 characters are allowed.", "Questo nome è troppo lungo: sono ammessi 255 caratteri.";
        TAKEN = "There is already something with this name here.", "Qui c’è già qualcosa con questo nome.";
    }
}

/// What came of copying, moving or deleting, when it was not simply done.
pub mod outcome {
    use super::Text;
    words! {
        HALF = "One of the folders may be only partly done.", "Una delle cartelle potrebbe essere stata completata solo in parte.";
        SOME = "Not everything was done: {} of {} items.", "Non è stato fatto tutto: {} elementi su {}.";
        PART = "Not everything was done: some files were left out, or it was stopped on the way.",
            "Non è stato fatto tutto: alcuni file sono stati saltati, o l’operazione è stata interrotta.";
        COPY_SKIPPED = "{} of {} items copied, {} skipped.", "Copiati {} elementi su {}, saltati {}.";
        COPY_FILES_SKIPPED = "Copied, except for the files that were skipped.", "Copiato, tranne i file saltati.";
        COPY_STOPPED = "Stopped: {} of {} items were copied.", "Interrotto: copiati {} elementi su {}.";
        COPY_STOPPED_INSIDE = "Stopped: some files may not have been copied.", "Interrotto: alcuni file potrebbero non essere stati copiati.";
        COPY_FAILED = "{} of {} items were copied. Windows could not copy everything: {}", "Copiati {} elementi su {}. Windows non ha potuto copiare tutto: {}";
        COPY_FAILED_INSIDE = "Not all files were copied. Windows could not do it: {}", "Non tutti i file sono stati copiati. Windows non ha potuto farlo: {}";
        MOVE_SKIPPED = "{} of {} items moved, {} skipped.", "Spostati {} elementi su {}, saltati {}.";
        MOVE_FILES_SKIPPED = "Moved, except for the files that were skipped.", "Spostato, tranne i file saltati.";
        MOVE_STOPPED = "Stopped: {} of {} items were moved.", "Interrotto: spostati {} elementi su {}.";
        MOVE_STOPPED_INSIDE = "Stopped: some files may not have been moved.", "Interrotto: alcuni file potrebbero non essere stati spostati.";
        MOVE_FAILED = "{} of {} items were moved. Windows could not move everything: {}", "Spostati {} elementi su {}. Windows non ha potuto spostare tutto: {}";
        MOVE_FAILED_INSIDE = "Not all files were moved. Windows could not do it: {}", "Non tutti i file sono stati spostati. Windows non ha potuto farlo: {}";
        DELETE_SKIPPED = "{} of {} items deleted, {} skipped.", "Eliminati {} elementi su {}, saltati {}.";
        DELETE_FILES_SKIPPED = "Deleted, except for the files that were skipped.", "Eliminato, tranne i file saltati.";
        DELETE_STOPPED = "Stopped: {} of {} items were deleted.", "Interrotto: eliminati {} elementi su {}.";
        DELETE_STOPPED_INSIDE = "Stopped: some files may not have been deleted.", "Interrotto: alcuni file potrebbero non essere stati eliminati.";
        DELETE_FAILED = "{} of {} items were deleted. Windows could not delete everything: {}", "Eliminati {} elementi su {}. Windows non ha potuto eliminare tutto: {}";
        DELETE_FAILED_INSIDE = "Not all files were deleted. Windows could not do it: {}", "Non tutti i file sono stati eliminati. Windows non ha potuto farlo: {}";
    }
}

/// The window for the settings.
pub mod settings {
    use super::Text;
    words! {
        LOOK = "Look", "Aspetto";
        FILES = "Files", "File";
        ORDER = "Order and view", "Ordine e vista";
        START = "Start and Home", "Avvio e Home";
        WINDOWS = "Windows", "Windows";
        WINDOWS_INTRO = "Use this program where Windows would open its own Explorer. Windows Explorer stays on the PC, and switching something off here brings it back.",
            "Usa questo programma dove Windows aprirebbe il proprio Esplora file. Esplora file resta sul PC, e disattivando qualcosa qui torna come prima.";
        MAIN = "Use as the main file explorer", "Usa come gestore di file principale";
        MAIN_WHY = "Turns on everything on this page except what it leaves to you: folders that programs ask to “open”, and catching Win+E. Switched off, it turns everything off.",
            "Attiva tutto in questa pagina tranne due scelte che restano a te: le cartelle che i programmi chiedono di “aprire” e l’intercettazione di Win+E. Se la disattivi, disattiva tutto.";
        MAIN_BUT_BIN = "New in 0.8.18: the Recycle Bin on the desktop can open here too. Turn this on to add it; the rest is on already.",
            "Novità della 0.8.18: anche il Cestino del desktop può aprirsi qui. Attiva questa per aggiungerlo; il resto è già attivo.";
        STARTED_FROM = "Windows starts the program from {}. If you move it, open it once from the new place.",
            "Windows avvia il programma da {}. Se lo sposti, aprilo una volta dalla nuova posizione.";
        OTHER_COPY = "Windows starts another copy of this program", "Windows avvia un’altra copia di questo programma";
        USE_THIS = "Use this one", "Usa questa";
        OPENING = "Opening folders", "Apertura delle cartelle";
        ENTRY = "Entry in the right-click menu", "Voce nel menu del tasto destro";
        ENTRY_WHY = "On folders and drives, in Windows Explorer and on the desktop. In Windows 11 it is under “Show more options”.",
            "Su cartelle e unità, in Esplora file e sul desktop. In Windows 11 si trova in “Mostra altre opzioni”.";
        ENTRY_TITLE = "Open in Comet", "Apri in Comet";
        FOLDERS_HERE = "Open folders with this program", "Apri le cartelle con questo programma";
        FOLDERS_HERE_WHY = "When you double-click a folder on the desktop, or another program opens one. Some programs start Windows Explorer directly, and that stays so.",
            "Quando fai doppio clic su una cartella del desktop o un altro programma ne apre una. Alcuni programmi avviano direttamente Esplora file, e per loro non cambia.";
        PROGRAMS_HERE = "Also when a program asks Windows to “open” it", "Anche quando un programma chiede a Windows di “aprirla”";
        PROGRAMS_HERE_WHY = "For programs that still bring up Windows Explorer, as some do after unpacking an archive. “Open” in the right-click menu of a folder in Windows Explorer leads here too then.",
            "Per i programmi che fanno ancora comparire Esplora file, come alcuni dopo aver estratto un archivio. Anche “Apri” nel menu del tasto destro di una cartella in Esplora file porta allora qui.";
        BIN_HERE = "Open the Recycle Bin on the desktop with this program", "Apri il Cestino del desktop con questo programma";
        BIN_HERE_WHY = "When you double-click its icon. “Open” in its right-click menu still shows the window of Windows.",
            "Quando fai doppio clic sulla sua icona. “Apri” nel menu del tasto destro mostra ancora la finestra di Windows.";
        WIN_E = "Win+E opens this program", "Win+E apre questo programma";
        WIN_E_WHY = "So does starting Windows Explorer without a folder. Some new versions of Windows open their own Explorer all the same; then the next switch helps.",
            "Lo stesso vale quando si avvia Esplora file senza una cartella. Alcune versioni nuove di Windows aprono comunque il proprio Esplora file: allora serve l’opzione qui sotto.";
        WIN_E_TRY = "Not seen to work yet: press Win+E once. If Windows Explorer opens instead, this Windows does not ask which program to use, and the next switch helps. If nothing opens, another program may be taking the keys, or they are swapped on the keyboard.",
            "Non ha ancora funzionato: premi una volta Win+E. Se invece si apre Esplora file, questo Windows non chiede quale programma usare e serve l’opzione qui sotto. Se non si apre nulla, forse un altro programma intercetta i tasti, oppure sono scambiati sulla tastiera.";
        WIN_E_OFF = "Win+E is switched off in Windows, so it opens nothing. This program does not change that.",
            "In Windows la combinazione Win+E è disattivata, quindi non apre nulla. Questo programma non lo cambia.";
        CATCH = "Catch Win+E while waiting beside the clock", "Intercetta Win+E mentre aspetta accanto all’orologio";
        CATCH_WHY = "For when Windows opens its own Explorer all the same. For this, Windows shows Comet every key that is pressed; Comet only looks for Win+E and keeps nothing. Some antivirus programs or games may not like it.",
            "Per quando Windows apre comunque il proprio Esplora file. Per farlo, Windows mostra a Comet ogni tasto premuto; Comet cerca solo Win+E e non conserva nulla. Ad alcuni antivirus o giochi potrebbe non piacere.";
        CATCH_NEEDS = "For this, “Win+E opens this program” and “Keep running when the window is closed” have to be on.",
            "Per questo devono essere attivi “Win+E apre questo programma” e “Resta in esecuzione quando la finestra è chiusa”.";
        CATCH_FAILS = "Windows does not allow it, or has stopped it. Switch it off and on again.",
            "Windows non lo permette o l’ha interrotto. Disattivalo e attivalo di nuovo.";
        BACKGROUND = "In the background", "In background";
        KEEP = "Keep running when the window is closed", "Resta in esecuzione quando la finestra è chiusa";
        KEEP_WHY = "It waits beside the clock, where a click opens a window, and uses a little memory.", "Aspetta accanto all’orologio, dove un clic apre una finestra, e usa un po’ di memoria.";
        AT_LOGIN = "Start with Windows", "Avvia con Windows";
        AT_LOGIN_OFF = "Switched off in the settings of Windows. You can turn it on there: Apps, Startup.", "Disattivato nelle impostazioni di Windows. Puoi attivarlo lì: App, Avvio.";
        NOT_TAKEN = "Windows did not accept this.", "Windows non l’ha accettato.";
        MAY_NAME = "The program is in this folder:\n\n{}\n\nFrom now on Windows starts it from there. If you move or delete it, folders may not open until you start it once from its new place. You can switch this off here at any time.\n\nGo on?",
            "Il programma è in questa cartella:\n\n{}\n\nDa ora Windows lo avvia da lì. Se lo sposti o lo elimini, le cartelle potrebbero non aprirsi finché non lo avvii una volta dalla nuova posizione. Puoi disattivarlo qui in qualsiasi momento.\n\nContinuare?";
        WAITING_OPEN = "Open a window", "Apri una finestra";
        WAITING_QUIT = "Quit", "Esci";
        MENU = "Right-click menu", "Menu del tasto destro";
        MENU_INTRO = "Programs that are switched on appear directly in the menu, in this order. The others are under “More programs”. Asking all programs takes a few seconds when this page is opened for the first time.",
            "I programmi attivati compaiono direttamente nel menu, in quest’ordine. Gli altri sono in “Altri programmi”. La prima volta che apri questa pagina, chiederli tutti richiede qualche secondo.";
        MENU_OF = "Show the rows for", "Mostra le righe per";
        MENU_FILES = "Files", "File";
        MENU_FOLDERS = "Folders", "Cartelle";
        MENU_PLACE = "Empty place", "Spazio vuoto";
        MENU_PROGRAMS = "Programs", "Programmi";
        MENU_ROWS_INTRO = "Rows that are switched on appear in the menu, in this order. Drag a row to move it, or use the arrows. What is switched off still works with its key.",
            "Le righe attivate compaiono nel menu, in quest’ordine. Trascina una riga per spostarla o usa le frecce. Ciò che è disattivato funziona ancora con il suo tasto.";
        MENU_USUAL = "Usual rows and order", "Righe e ordine abituali";
        MENU_USUAL_WHY = "Brings back this list as it was to begin with. The other lists stay as they are.", "Riporta questo elenco com’era all’inizio. Gli altri elenchi restano come sono.";
        MENU_USUAL_DO = "Bring back", "Ripristina";
        MENU_ONLY_PROGRAMS = "Only for programs", "Solo per i programmi";
        MENU_ONLY_DRIVES = "Only for drives that can be taken out", "Solo per le unità rimovibili";
        MENU_ONLY_RESULTS = "Only in search results and when the folders inside are shown too", "Solo nei risultati di una ricerca e quando si vedono anche le cartelle interne";
        MENU_ONLY_BIN = "Only in the Recycle Bin", "Solo nel Cestino";
        MENU_ONLY_BLOCKED = "Only for files that came from the internet", "Solo per i file arrivati da Internet";
        MENU_ONLY_HIDDEN = "Only for hidden items", "Solo per gli elementi nascosti";
        MENU_WHICH_PROGRAMS = "Which ones is chosen under “Programs” above.", "Quali, si sceglie sopra in “Programmi”.";
        MENU_ALWAYS = "Always there, so that nothing gets out of reach", "C’è sempre, così tutto resta raggiungibile";
        DIRECTLY = "Programs shown directly", "Programmi mostrati direttamente";
        DIRECTLY_WHY = "A higher number switches on the next ones in the list, a lower one switches off the last.", "Un numero più alto attiva i successivi nell’elenco, uno più basso disattiva gli ultimi.";
        MOUSE = "Mouse and preview", "Mouse e anteprima";
        ORDER_INTRO = "This applies to every folder. A folder where you change the columns, the order, the groups, the view or the size keeps its own.",
            "Vale per tutte le cartelle. Una cartella in cui cambi le colonne, l’ordine, i gruppi, la vista o la dimensione mantiene i propri.";
        THEME = "Theme", "Tema";
        THEME_WHY = "“Same as Windows” changes between dark and light together with Windows.",
            "“Come Windows” passa da scuro a chiaro insieme a Windows.";
        DARK = "Dark", "Scuro";
        LIGHT = "Light", "Chiaro";
        FROSTED_LIGHT = "Frosted light", "Satinato chiaro";
        FROSTED_DARK = "Frosted dark", "Satinato scuro";
        ACCENT = "Accent colour", "Colore principale";
        ACCENT_WHY = "The first one is the colour set in Windows.", "Il primo è il colore impostato in Windows.";
        TEXT = "Text size", "Dimensione del testo";
        SMALL = "Small", "Piccolo";
        NORMAL = "Normal", "Normale";
        MEDIUM = "Medium", "Medio";
        LARGE = "Large", "Grande";
        LARGER = "Larger", "Più grande";
        VERY_LARGE = "Very large", "Molto grande";
        LARGEST = "Largest", "Massimo";
        MOVEMENT = "Movement", "Movimento";
        MOVEMENT_WHY = "When you change tabs, go into a folder or open the preview. With Glint also when you change the view or the size, and under the mouse.",
            "Quando cambi scheda, entri in una cartella o apri l’anteprima. Con Glint anche quando cambi vista o dimensione, e sotto il mouse.";
        MOVES_NOT = "Off", "Spento";
        AS_COMET = "Comet", "Comet";
        AS_GLINT = "Glint", "Glint";
        TEMPO = "Kind of movement", "Tipo di movimento";
        TEMPO_WHY = "“Springy” goes a little past its place and comes back.", "“Elastico” va un po’ oltre il suo posto e torna indietro.";
        QUICK = "Quick", "Veloce";
        USUAL = "Usual", "Normale";
        SLOW = "Slow", "Lento";
        SPRINGY = "Springy", "Elastico";
        MOVEMENT_OFF = "Animations are turned off in Windows, so nothing moves here either.",
            "In Windows le animazioni sono disattivate, quindi anche qui non si muove niente.";
        LANGUAGE = "Language", "Lingua";
        LANGUAGE_WHY = "“Same as Windows” is English where there is no translation.", "“Come Windows” è l’inglese dove manca una traduzione.";
        LINES_OF_NAMES = "Lines for a file name in the grid", "Righe per il nome di un file nella griglia";
        LINES_WHY = "A selected file always shows its whole name.", "Un file selezionato mostra sempre il nome intero.";
        PICTURES = "Picture size in the grid", "Dimensione delle immagini nella griglia";
        PICTURES_LIST = "Picture size in the list", "Dimensione delle immagini nell’elenco";
        PICTURES_WHY = "For folders without a size of their own. You change a single folder at the bottom right of the window, or with Ctrl and the wheel.",
            "Per le cartelle senza una dimensione propria. Una singola cartella si cambia in basso a destra nella finestra, o con Ctrl e la rotellina.";
        SPACE = "Space between items", "Spazio tra gli elementi";
        SPACE_WIDE = "Wide", "Ampio";
        SPACE_NORMAL = "Normal", "Normale";
        SPACE_COMPACT = "Compact", "Compatto";
        FOLDER_LOOKS = "Folders", "Cartelle";
        FOLDER_LOOKS_WHY = "The newest pictures directly in a folder. Without pictures, folders are not looked into.", "Le immagini più recenti direttamente in una cartella. Senza immagini, le cartelle non vengono esaminate.";
        LOOK_TOP = "Pictures on top", "Immagini in alto";
        LOOK_FAN = "Pictures fanned out", "Immagini a ventaglio";
        LOOK_INSIDE = "Inside, as in Windows", "Dentro, come in Windows";
        LOOK_NONE = "Without pictures", "Senza immagini";
        PLACE_ICONS = "Icons of places", "Icone delle posizioni";
        PLACE_ICONS_WHY = "In the sidebar, on Home and in tabs.", "Nella barra laterale, nella Home e nelle schede.";
        ICONS_ONE = "One colour", "Un solo colore";
        ICONS_LINES = "Lines in colour", "Linee colorate";
        ICONS_FULL = "Full colour", "A colori";
        NO_OWN = "None at the moment.", "Al momento nessuna.";
        ONE_OWN = "1 place keeps its own.", "1 posizione mantiene i propri.";
        OWN = "{} places keep their own.", "{} posizioni mantengono i propri.";
        SHOW_AS = "Show files as", "Mostra i file come";
        ORDER_BY = "Order by", "Ordina per";
        DIRECTION = "Direction", "Direzione";
        DIRECTION_WHY = "A to Z also means small to large and old to new.", "Dalla A alla Z vale anche dal piccolo al grande e dal vecchio al nuovo.";
        UPWARDS = "A to Z", "A – Z";
        DOWNWARDS = "Z to A", "Z – A";
        FOLDERS_AND_FILES = "Folders and files", "Cartelle e file";
        RESET_WHAT = "Folders with their own columns, order, view or size", "Cartelle con colonne, ordine, vista o dimensione propri";
        RESET = "Reset all", "Reimposta tutte";
        AT_START = "When the program starts", "All’avvio del programma";
        OPEN_HOME = "Open Home", "Apri Home";
        OPEN_TABS = "Open the tabs from last time", "Apri le schede dell’ultima volta";
        RECENT = "Recent files on Home", "File recenti nella Home";
        RECENT_WHY = "The files you opened last, from the list that Windows keeps.", "Gli ultimi file aperti, dall’elenco tenuto da Windows.";
        RECENT_OFF = "Windows keeps no list of them on this PC. You can turn that on in the settings of Windows: Personalisation, Start, “Show recommended files in Start, recent files in File Explorer and items in Jump Lists”.",
            "Su questo PC Windows non tiene un elenco. Puoi attivarlo nelle impostazioni di Windows: Personalizzazione, Start, “Recenti”, “Visualizza file recenti e suggeriti”.";
        RECENT_FORBIDDEN = "Windows keeps no list of them on this PC, because a policy forbids it.",
            "Su questo PC Windows non tiene un elenco, perché un criterio lo vieta.";
        WHEEL_CLICK = "Distance of one wheel click", "Distanza di uno scatto della rotellina";
        WHEEL_WHY = "The touchpad is not affected.", "Il touchpad non cambia.";
        SHORT = "Short", "Breve";
        LONG = "Long", "Lunga";
        PREVIEW_BESIDE = "Preview at the side", "Anteprima a lato";
        TICKS = "Boxes for selecting", "Caselle di selezione";
        TICKS_WHY = "Selects several files without holding Ctrl.", "Selezionano più file senza tenere premuto Ctrl.";
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Text> {
        [
            common::ALL,
            keys::ALL,
            controls::ALL,
            preview::ALL,
            pane::ALL,
            view::ALL,
            files::ALL,
            works::ALL,
            menus::ALL,
            archives::ALL,
            dragging::ALL,
            names::ALL,
            outcome::ALL,
            settings::ALL,
        ]
        .concat()
    }

    #[test]
    fn translations_have_the_same_gaps() {
        for text in all() {
            let gaps = |s: &str| (s.matches("{}").count(), s.matches("%1").count());
            assert_eq!(gaps(text.en), gaps(text.it), "{text:?}");
            assert!(!text.it.trim().is_empty());
            // A name inside curly brackets would be shown as it is.
            assert!(!text.en.replace("{}", "").contains(['{', '}']), "{text:?}");
            assert!(
                !text.it.replace("{}", "").contains(['{', '}', '\'']),
                "{text:?}"
            );
            // A sentence is one in both.
            let end = |s: &str| s.ends_with(['.', '?']);
            assert_eq!(end(text.en), end(text.it), "{text:?}");
        }
    }

    #[test]
    fn a_name_may_look_like_a_gap() {
        let text = pane::NOTHING_IN.fill(&[&"{}", &"x"]);
        assert_eq!(text, "Nothing in {} is called “x”");
    }

    #[test]
    fn names_are_understood_in_both_languages() {
        for typed in ["this pc", "Questo PC"] {
            assert!(is(common::THIS_PC, typed));
        }
        assert!(!is(common::HOME, "casa"));
    }
}
