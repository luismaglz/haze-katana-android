//! The two languages of the window. English is what the code says; Polish is looked up here.

use std::cell::Cell;

thread_local! {
    // everything with words runs on the window's thread
    static POLISH: Cell<bool> = const { Cell::new(false) };
}

/// The value of the `lang` setting: 0 English, 1 Polish.
pub fn set(lang: i32) {
    POLISH.set(lang == 1);
}

pub fn polish() -> bool {
    POLISH.get()
}

/// The text in the chosen language; one the table does not know stays as it is.
pub fn t(text: &str) -> &str {
    if !polish() {
        return text;
    }
    find(text).unwrap_or(text)
}

/// The text with its `{}` filled in order.
pub fn fill(text: &str, with: &[&str]) -> String {
    let mut parts = t(text).split("{}");
    let mut out = parts.next().unwrap_or_default().to_string();
    for (i, p) in parts.enumerate() {
        out += with.get(i).unwrap_or(&"");
        out += p;
    }
    out
}

fn find(text: &str) -> Option<&'static str> {
    PL.iter().find(|p| p.0 == text).map(|p| p.1)
}

#[rustfmt::skip]
const PL: &[(&str, &str)] = &[
    // pages and buttons
    ("Play", "Graj"),
    ("Songs", "Utwory"),
    ("Learn", "Nauka"),
    ("Settings", "Ustawienia"),
    ("Connect the Yamaha with a USB cable and turn it on", "Podłącz Yamahę kablem USB i włącz ją"),
    ("panel only", "tylko panel"),
    ("Remove from favourites", "Usuń z ulubionych"),
    ("Add to favourites", "Dodaj do ulubionych"),
    ("Delete set", "Usuń zestaw"),
    ("Left hand split", "Granica lewej ręki"),
    ("Octave", "Oktawa"),
    ("Remove layer", "Usuń warstwę"),
    ("Stop", "Zatrzymaj"),
    ("Rhythm", "Rytm"),
    ("Tempo", "Tempo"),
    ("Finish", "Zakończ"),
    ("Record", "Nagraj"),
    ("Play back", "Odtwórz"),
    ("Learn it", "Ucz się"),
    ("Recording, play now", "Nagrywam, graj"),
    ("Transpose", "Transpozycja"),
    ("Save set", "Zapisz zestaw"),
    ("Name, e.g. My ballad", "Nazwa, np. Moja ballada"),
    ("Cancel", "Anuluj"),
    ("Save", "Zapisz"),
    ("Back to the panel voice", "Wróć do brzmienia z panelu"),
    ("Choose a set or a voice below", "Wybierz zestaw albo brzmienie poniżej"),
    ("Sets", "Zestawy"),
    ("Voices", "Brzmienia"),
    ("Search sets, e.g. strings", "Szukaj zestawu, np. smyczki"),
    ("Search voices, e.g. piano or 98", "Szukaj brzmienia, np. piano albo 98"),
    ("Delete song", "Usuń utwór"),
    ("Add a MIDI file", "Dodaj plik MIDI"),
    ("Slower", "Wolniej"),
    ("Faster", "Szybciej"),
    ("Wait for me", "Czekaj na mnie"),
    ("In tempo", "W tempie"),
    ("Listen", "Posłuchaj"),
    ("finger", "palec"),
    ("passed", "zaliczone"),
    ("Step passed", "Krok zaliczony"),
    ("Once more", "Jeszcze raz"),
    ("Repeat", "Powtórz"),
    ("Lesson plan", "Plan nauki"),
    ("Bar", "Takt"),
    ("bar", "takt"),
    ("Keyboard", "Klawiatura"),
    ("Pause", "Pauza"),
    ("less", "mniej"),
    ("more", "więcej"),
    // the lesson
    ("Right hand", "Prawa ręka"),
    ("Left hand", "Lewa ręka"),
    ("Both hands", "Obie ręce"),
    ("Bar {}", "Takt {}"),
    ("Bars {}–{}", "Takty {}–{}"),
    ("Whole song, both hands", "Cały utwór, obie ręce"),
    ("Whole song", "Cały utwór"),
    ("To finish", "Na koniec"),
    ("Most mistakes in bar {}.", "Najwięcej pomyłek w takcie {}."),
    ("Not a single mistake.", "Bez jednej pomyłki."),
    ("Try again", "Spróbuj znowu"),
    ("Now the whole song.", "Teraz cały utwór."),
    ("Now {}, {}.", "Teraz {}, {}."),
    ("Next", "Dalej"),
    ("That was the last step of this song.", "To był ostatni krok tego utworu."),
    ("Play it faster", "Zagraj szybciej"),
    ("Take it easy, slow down a little.", "Spokojnie, zwolnij trochę tempo."),
    ("You need {}% to pass.", "Do zaliczenia potrzeba {}%."),
    ("End of the step", "Koniec kroku"),
    ("Listen and watch the keys", "Słuchaj i patrz na klawisze"),
    ("Press Start to listen", "Naciśnij Start, żeby posłuchać"),
    ("Paused, next", "Pauza, dalej"),
    ("Press Start", "Naciśnij Start"),
    ("You start with", "Zaczynasz od"),
    ("Playing from memory", "Grasz z pamięci"),
    ("Press", "Naciśnij"),
    ("Now", "Teraz"),
    // sounds
    ("Main", "Główne"),
    ("Panel voice", "Brzmienie z panelu"),
    ("Add a second voice", "Dodaj drugie brzmienie"),
    ("Split the keyboard", "Podziel klawiaturę"),
    ("oct. {}", "okt. {}"),
    ("to {}", "do {}"),
    ("Yamaha plays its own voice", "Yamaha gra swoim brzmieniem"),
    ("New set", "Nowy zestaw"),
    ("Volume", "Głośność"),
    ("Balance", "Balans"),
    ("Filter", "Filtr"),
    ("Resonance", "Rezonans"),
    ("Attack", "Atak"),
    ("Release", "Zanik"),
    ("Reverb", "Pogłos"),
    ("R{}", "P{}"),
    ("All", "Wszystkie"),
    ("Favourites", "Ulubione"),
    ("Other", "Pozostałe"),
    ("Mine", "Moje"),
    ("{} of {}", "{} z {}"),
    ("Click the star next to a voice", "Kliknij gwiazdkę przy brzmieniu"),
    ("No such voice", "Nie ma takiego brzmienia"),
    ("Set up a sound and click Save set", "Ustaw brzmienie i kliknij Zapisz zestaw"),
    ("No such set", "Nie ma takiego zestawu"),
    ("Nothing was played", "Nic nie zagrano"),
    ("Electric pianos", "Pianina elektryczne"),
    ("Pianos", "Fortepiany"),
    ("Organs and accordions", "Organy i akordeony"),
    ("Basses", "Basy"),
    ("Guitars and plucked", "Gitary i szarpane"),
    ("Strings and orchestra", "Smyczki i orkiestra"),
    ("Winds", "Dęte"),
    ("Voices and choirs", "Głosy i chóry"),
    ("Synthesizers", "Syntezatory"),
    ("Bells and percussion", "Dzwonki i perkusja"),
    ("Metronome 4/4", "Metronom 4/4"),
    ("Metronome 3/4", "Metronom 3/4"),
    ("Metronome 2/4", "Metronom 2/4"),
    ("Ballad", "Ballada"),
    ("Waltz", "Walc"),
    ("March", "Marsz"),
    // ready sets
    ("Organs", "Organy"),
    ("Orchestra", "Orkiestra"),
    ("Christmas", "Święta"),
    ("The 80s", "Lata 80."),
    ("Atmospheric", "Nastrojowe"),
    ("World", "Świat"),
    ("Electronic", "Elektronika"),
    ("Concert hall", "Sala koncertowa"),
    ("Warm evening", "Ciepły wieczór"),
    ("Bright pop", "Jasny pop"),
    ("Corner bar", "Bar na rogu"),
    ("Electric with tremolo", "Elektryczne z tremolo"),
    ("Harpsichord at court", "Klawesyn na dworze"),
    ("Piano and strings", "Fortepian i smyczki"),
    ("Piano and choir", "Fortepian i chór"),
    ("Piano and warm pad", "Fortepian i ciepłe tło"),
    ("Piano in octaves", "Fortepian w oktawach"),
    ("Piano with bells", "Fortepian z dzwonkami"),
    ("Electric and pad", "Elektryczne i tło"),
    ("Digital and strings", "Cyfrowe i smyczki"),
    ("Guitar and strings", "Gitara i smyczki"),
    ("Flute and harp", "Flet i harfa"),
    ("Violin and cello", "Skrzypce i wiolonczela"),
    ("Strings and horn", "Smyczki i róg"),
    ("Double bass and piano", "Kontrabas i fortepian"),
    ("Bass and electric", "Bas i elektryczne"),
    ("Vibraphone and double bass", "Wibrafon i kontrabas"),
    ("Organ with bass", "Organy z basem"),
    ("Strings and flute", "Smyczki i flet"),
    ("Strings and trumpet", "Smyczki i trąbka"),
    ("Electric and saxophone", "Elektryczne i saksofon"),
    ("Bass and guitar", "Bas i gitara"),
    ("Organ and choir", "Organy i chór"),
    ("Village fair", "Festyn"),
    ("Full band", "Cała kapela"),
    ("Evening club", "Wieczorny klub"),
    ("Church", "Kościół"),
    ("Cathedral", "Katedra"),
    ("Rock organ", "Rockowe"),
    ("Jazz with rotary speaker", "Jazz z głośnikiem"),
    ("Reed organ", "Fisharmonia"),
    ("Full orchestra", "Pełna orkiestra"),
    ("Fanfare", "Fanfara"),
    ("Chamber strings", "Kameralne smyczki"),
    ("Pizzicato and harp", "Pizzicato i harfa"),
    ("Timpani and marcato", "Kotły i marcato"),
    ("Woodwinds", "Dęte drewniane"),
    ("Bells and strings", "Dzwonki i smyczki"),
    ("Music box", "Pozytywka"),
    ("Pastorale", "Pastorałka"),
    ("Winter night", "Zimowa noc"),
    ("Carol in church", "Kolęda w kościele"),
    ("Sleigh ride", "Sanie"),
    ("Slow hit", "Wolny przebój"),
    ("Synth brass", "Blacha z syntezatora"),
    ("Neon lights", "Neony"),
    ("Fanfares and bass", "Fanfary i bas"),
    ("CP80 piano", "Fortepian CP80"),
    ("Cosmos", "Kosmos"),
    ("Rain", "Deszcz"),
    ("Glacier", "Lodowiec"),
    ("Harp and voices", "Harfa i głosy"),
    ("Sky", "Niebo"),
    ("Classical guitar", "Gitara klasyczna"),
    ("Paris", "Paryż"),
    ("Scotland", "Szkocja"),
    ("Japan", "Japonia"),
    ("India", "Indie"),
    ("Caribbean", "Karaiby"),
    ("Africa", "Afryka"),
    ("Club", "Klub"),
    ("Trance", "Trans"),
    ("Acid bass", "Kwaśny bas"),
    ("Calm waves", "Spokojne fale"),
    ("Eight bits", "Osiem bitów"),
    // songs
    ("Your own", "Własny"),
    ("Beginner", "Na start"),
    ("Easy", "Łatwy"),
    ("Medium", "Średni"),
    ("Hard", "Trudny"),
    ("Very hard", "Bardzo trudny"),
    ("Own", "Własne"),
    ("Carols", "Kolędy"),
    ("Well known", "Znane"),
    ("Classical", "Klasyka"),
    ("Exercises", "Wprawki"),
    ("Recording", "Nagranie"),
    ("Your file", "Twój plik"),
    ("{} is now in {}", "{} jest teraz w {}"),
    ("Copy .mid files to {}", "Skopiuj pliki .mid do {}"),
    ("the file is too big for a MIDI song", "plik jest za duży jak na utwór MIDI"),
    ("this is not a file", "to nie jest plik"),
    ("a song with this name is already here", "utwór o tej nazwie już tu jest"),
    ("no free name left", "brak wolnej nazwy"),
    ("this is not your own song", "to nie jest własny utwór"),
    ("the MIDI file has no time division", "plik MIDI bez podziału czasu"),
    ("the MIDI file has a damaged header", "plik MIDI ma uszkodzony nagłówek"),
    ("there are no notes to play in the file", "w pliku nie ma nut do zagrania"),
    ("Ode to Joy", "Oda do radości"),
    ("Minuet in G major", "Menuet G-dur"),
    ("traditional", "melodia tradycyjna"),
    ("French tune", "melodia francuska"),
    ("Polish carol", "kolęda polska"),
    ("English tune", "melodia angielska"),
    ("German tune", "melodia niemiecka"),
    ("Welsh tune", "melodia walijska"),
    ("Latin hymn", "melodia łacińska"),
    ("Scottish tune", "melodia szkocka"),
    ("Viennese tune", "melodia wiedeńska"),
    ("exercise", "wprawka"),
    ("Frère Jacques", "Panie Janie"),
    ("Mary Had a Little Lamb", "Mary miała owieczkę"),
    ("The Kitten on the Fence", "Wlazł kotek na płotek"),
    ("Twinkle, Twinkle, Little Star", "Gwiazdko, gwiazdko"),
    ("London Bridge", "Most w Londynie"),
    ("Old MacDonald Had a Farm", "Stary Donald farmę miał"),
    ("Silent Night", "Cicha noc"),
    ("Patty and Mildred Hill", "Patty i Mildred Hill"),
    ("Oh du lieber Augustin", "Ach, mój miły Augustynie"),
    ("Lullaby", "Kołysanka"),
    ("Für Elise, theme", "Dla Elizy, temat"),
    ("Canon in D major, simplified", "Kanon D-dur, uproszczony"),
    ("Prelude in C major", "Preludium C-dur"),
    ("Swan Lake, theme", "Jezioro łabędzie, temat"),
    ("Pyotr Tchaikovsky", "Piotr Czajkowski"),
    ("From the New World, Largo", "Z Nowego Świata, Largo"),
    ("Morning Mood", "Poranek"),
    ("Five fingers", "Pięć palców"),
    ("C major scale", "Gama C-dur"),
    ("Chords C, F, G", "Akordy C, F, G"),
    ("Hanon no. 1, going up", "Hanon nr 1, w górę"),
    // settings
    ("Playing with the app", "Granie z programem"),
    ("Keys and tuning", "Klawisze i strojenie"),
    ("App", "Program"),
    ("Language", "Język"),
    ("Note names", "Nazwy nut"),
    ("On the falling notes and in the hint", "Na spadających nutach i w podpowiedzi"),
    ("Hidden", "Ukryte"),
    ("Light up the next key", "Podświetlaj następny klawisz"),
    ("Turn off to play from memory", "Wyłącz, żeby grać z pamięci"),
    ("Step passed from", "Krok zaliczony od"),
    ("Tempo of a new step", "Tempo nowego kroku"),
    ("Percent of the song's tempo", "Procent tempa utworu"),
    ("Loop the step", "Powtarzaj krok w kółko"),
    ("No result window after each pass", "Bez okna z wynikiem po każdym razie"),
    ("Change the tempo for me", "Sam zmieniaj tempo"),
    ("5% faster after a clean pass, slower after a weak one", "Po czystym powtórzeniu o 5% szybciej, po słabym wolniej"),
    ("Watch long notes", "Pilnuj długich nut"),
    ("Wait for me: a note must be held to its end", "Czekaj na mnie: nutę trzeba trzymać do końca"),
    ("Notes shown ahead", "Ile nut widać z góry"),
    ("Few", "Mało"),
    ("Some", "Średnio"),
    ("Many", "Dużo"),
    ("Count-in", "Odliczanie"),
    ("Before the start in the In tempo mode", "Przed startem w trybie W tempie"),
    ("None", "Brak"),
    ("1 bar", "1 takt"),
    ("2 bars", "2 takty"),
    ("Metronome in songs", "Metronom w piosence"),
    ("Voice", "Brzmienie"),
    ("Plays the other hand", "Gra drugą rękę"),
    ("Piano", "Fortepian"),
    ("Organ", "Organy"),
    ("Strings", "Smyczki"),
    ("App volume", "Głośność programu"),
    ("Rhythm and metronome volume", "Głośność rytmu i metronomu"),
    ("Touch", "Siła uderzenia"),
    ("Light: loud with little force", "Lekka: łatwo głośno"),
    ("Light", "Lekka"),
    ("Normal", "Zwykła"),
    ("Heavy", "Ciężka"),
    ("Fixed", "Stała"),
    ("Semitones", "Półtony"),
    ("Tuning", "Strojenie"),
    ("Pitch of the note A", "Wysokość dźwięku A"),
    ("Reverb type", "Rodzaj pogłosu"),
    ("On the Yamaha too", "Także w Yamasze"),
    ("No change", "Bez zmian"),
    ("Hall", "Sala"),
    ("Room", "Pokój"),
    ("Stage", "Scena"),
    ("Plate", "Płyta"),
    ("Chorus type", "Rodzaj chorusu"),
    ("Show at startup", "Po uruchomieniu pokaż"),
    ("Play a chord after choosing a sound", "Zagraj akord po wyborze brzmienia"),
    ("Remember the last sound", "Pamiętaj ostatnie brzmienie"),
    ("Brings it back at startup", "Przywraca je po uruchomieniu"),
    ("Sound stuck?", "Dźwięk się zawiesił?"),
    ("Silences all notes and gives the Yamaha its own sound back", "Ucisza wszystkie nuty i oddaje Yamasze jej własny dźwięk"),
    ("Silence all", "Ucisz wszystko"),
    ("Your songs and recordings", "Twoje utwory i nagrania"),
    ("MIDI files on disk", "Pliki MIDI na dysku"),
    ("Open folder", "Otwórz folder"),
    ("Default settings", "Ustawienia początkowe"),
    ("Progress, own sets and the language stay", "Postęp nauki, własne zestawy i język zostają"),
    ("Restore", "Przywróć"),
    // the command line
    ("unknown option {}", "nieznana opcja {}"),
    ("cannot open the window: {}", "nie mogę otworzyć okna: {}"),
    ("--png: no file name", "--png: brak nazwy pliku"),
    ("--size: must look like 1360x860", "--size: ma być np. 1360x860"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Kind;
    use crate::{lessons, rhythm, settings, songs, sounds};

    /// The same in both languages.
    const SAME: &[&str] = &[
        "Dual",
        "Split",
        "Chorus",
        "Celeste",
        "Flanger",
        "Gospel",
        "Buenos Aires",
        "Start",
        "English",
        "Polski",
        "C D E",
        "Do Re Mi",
        "E-piano",
        "Pop",
        "Rock",
        "Disco",
        "Swing",
        "Bossa nova",
        "Reggae",
        "Polka",
        "70%",
        "80%",
        "90%",
        "100%",
        "Jingle Bells",
        "We Wish You a Merry Christmas",
        "Joy to the World",
        "O Tannenbaum",
        "Deck the Halls",
        "Adeste fideles",
        "Happy Birthday",
        "When the Saints",
        "Amazing Grace",
        "Yankee Doodle",
        "Auld Lang Syne",
        "Greensleeves",
        "Lulajże, Jezuniu",
        "Wśród nocnej ciszy",
        "spiritual",
        "Lowell Mason",
        "Franz Xaver Gruber",
        "James Lord Pierpont",
        "Johannes Brahms",
        "Ludwig van Beethoven",
        "Johann Pachelbel",
        "Johann Sebastian Bach",
        "Antonín Dvořák",
        "Edvard Grieg",
        "Charles-Louis Hanon",
        "Christian Petzold",
    ];

    /// What stands in quotes right after each `mark`.
    fn quoted<'a>(code: &'a str, mark: &'a str) -> impl Iterator<Item = &'a str> {
        let after = code.split(mark).skip(1);
        after.filter_map(|s| s.trim_start().strip_prefix('"')?.split('"').next())
    }

    #[test]
    fn every_text_has_its_polish_one() {
        let mut all: Vec<String> = vec![];
        let mut add = |s: &str| all.push(s.to_string());
        for d in settings::ALL {
            [d.group, d.title, d.note].into_iter().for_each(&mut add);
            match d.kind {
                Kind::Pick(names) => names.iter().copied().for_each(&mut add),
                Kind::Button(text) => add(text),
                _ => {}
            }
        }
        sounds::KNOBS.iter().for_each(|k| add(k.0));
        sounds::GROUPS.into_iter().for_each(&mut add);
        sounds::presets().iter().for_each(|p| add(&p.1.name));
        songs::GROUPS.into_iter().for_each(&mut add);
        rhythm::ALL.iter().for_each(|r| add(r.name));
        for l in lessons::built_in() {
            add(&l.title);
            add(&l.author);
        }
        for ui in [
            include_str!("../ui/keys.slint"),
            include_str!("../ui/learn.slint"),
            include_str!("../ui/parts.slint"),
            include_str!("../ui/stage.slint"),
        ] {
            quoted(ui, "Lang.t(").for_each(&mut add);
        }
        for code in [
            include_str!("app.rs"),
            include_str!("app/board.rs"),
            include_str!("lessons.rs"),
            include_str!("main.rs"),
            include_str!("shot.rs"),
        ] {
            for mark in ["(t(", " t(", "fill(", "Err(", "ok_or(", "next = "] {
                quoted(code, mark).for_each(&mut add);
            }
        }
        all.retain(|s| !s.is_empty() && !SAME.contains(&s.as_str()) && find(s).is_none());
        assert!(all.is_empty(), "no Polish for {all:#?}");
    }

    #[test]
    fn a_translation_keeps_every_gap() {
        for (en, pl) in PL {
            let gaps = |s: &str| s.matches("{}").count();
            assert_eq!(gaps(en), gaps(pl), "{en}");
        }
    }

    #[test]
    fn english_is_first_and_gaps_are_filled() {
        assert_eq!(settings::Settings::default().get("lang"), 0);
        assert_eq!(fill("Bars {}–{}", &["1", "4"]), "Bars 1–4");
        set(1);
        assert_eq!(fill("Bars {}–{}", &["1", "4"]), "Takty 1–4");
        assert_eq!(
            t("a name typed by the player"),
            "a name typed by the player"
        );
    }
}
