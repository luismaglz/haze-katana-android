# Haze Keys: aplikacja do Yamahy PSR-E473

„Haze Keys” to nazwa robocza. Stan na 2026-12-24: plan i próbnik `psr-probe`, aplikacji jeszcze nie ma.

## Cel

Osobna aplikacja do klawiszy: brzmienia, sceny, nagrywanie, nauka i ćwiczenie. Działa sama, bez Haze. Gdy obie są uruchomione, mają wspólne tempo, start i nagranie. Kod rozwijany razem, w jednym repozytorium.

## Decyzje

| Temat | Decyzja | Powód |
|---|---|---|
| Repozytorium | Ten sam workspace, drugi program `haze-keys` | Zmiana wspólnego kodu i obu aplikacji mieści się w jednym PR, a CI od razu sprawdza obie |
| Proces | Dwa osobne programy | Awaria jednej nie zabiera drugiej; gitarzysta nie ładuje kodu klawiszy |
| Wydania | Wspólny numer wersji, osobne paczki | Brak tabeli zgodności wersji |
| UI | Slint, renderer CPU | Ten sam wygląd co Haze, bez kontekstu GPU |
| Dźwięk klawiszy | Gra PSR, aplikacja steruje po MIDI | Bez opóźnienia i bez pisania syntezatora |
| Haze | Zachowuje dzisiejsze działanie | Wydzielanie wspólnego kodu nie może zmieniać brzmienia ani UI |

## Co wiemy o sprzęcie

Zmierzone na podłączonym egzemplarzu:

- USB `0499:1710`, nazwa `Digital Keyboard`, jeden port MIDI w obie strony.
- Klawisze są też kartą dźwiękową: stereo w obie strony, 16 bitów, wyłącznie 44,1 kHz.
- Na `F0 7E 7F 06 01 F7` (Identity Request) odpowiadają `F0 7E 7F 06 02 43 00 44 36 1F 00 00 00 03 F7`. Można je rozpoznawać tak jak Katanę, ale z ponawianiem: pierwsze zapytanie po przerwie bywa bez odpowiedzi.
- Stale wysyłają zegar MIDI (około 47 komunikatów na sekundę) i active sensing (5 na sekundę). Aplikacja musi je odsiewać przed UI, inaczej będzie się budzić bez potrzeby.

Reakcja na komunikaty wysłane na kanale 16, zmierzona na dźwięku z USB (`psr-probe test`):

| Funkcja | Komunikat | Działa | Zmiana drugiej nuty względem pierwszej |
|---|---|---|---|
| Nuta | note on/off | tak | gra i gaśnie |
| Brzmienie GM | CC 0, CC 32, program | tak | inna barwa |
| Głośność | CC 7 = 25 | tak | ciszej o 24 dB |
| Ekspresja | CC 11 = 30 | tak | ciszej o 25 dB |
| Panorama | CC 10 = 0 | tak | prawy kanał ciszej o 14 dB |
| Sustain | CC 64 = 127 | tak | nuta wybrzmiewa po puszczeniu |
| Pogłos | CC 91 = 127 | tak | głośniejszy ogon o 10 dB |
| Chorus | CC 93 = 127 | tak | głośniej o 5 dB |
| Filtr | CC 74 = 0 | tak | ciemniej, ciszej o 6 dB |
| Pitch bend | maksimum w górę | tak | wyższy dźwięk |

Kanał 16 to brzmienie sterowane z komputera. Komputer nie zmienia zwykłym program change brzmienia wybranego na panelu: po CC 0, CC 32 i programie 17 na kanale 1 nuta D5 grana z klawiatury miała to samo widmo co przed zmianą (różnica do około 2 dB w najniższych składowych). Kontrola: ta sama zmiana zadziałała na nuty wysyłane z komputera na kanale 1 (piąta i szósta składowa mocniejsze o 35 i 51 dB). Panel i komputer mają więc osobne brzmienia nawet na tym samym kanale.

Obejście działa (`psr-probe local`): po CC 122 = 0 na wszystkich kanałach klawiatura milknie, ale dalej wysyła nuty. Komputer odsyła je na kanał 16 z brzmieniem wybranym przez siebie. Nuta odesłana zaczynała się tak samo szybko jak zwykła, z dokładnością do około 2 ms; to wstępny wynik z jednej czystej nuty zwykłej i dwóch odesłanych.

Warunki dla aplikacji:

- Tryb włącza użytkownik, domyślnie jest wyłączony.
- Przy zamknięciu i po błędzie aplikacja wysyła CC 122 = 127. Po zabiciu procesu klawiatura zostaje niema, dlatego kolejne uruchomienie też zaczyna od CC 122 = 127.
- Trzeba odsyłać także pedał, pitch bend i gałki, a nie tylko nuty.

Z oficjalnego [Data List](https://data.yamaha.com/files/download/other_assets/4/1544204/psre473_en_fr_es_de_ja_dl_b0.pdf) (strony 35 i 36):

- Komunikaty z komputera nie zmieniają brzmień ani ustawień panelu. Wyjątki: strojenie oraz typ pogłosu i chorusu. To zgadza się z naszym pomiarem.
- Local Control (CC 122) jest oficjalnie obsługiwane, więc obejście z odsyłaniem nut nie jest sztuczką.
- Przy zegarze ustawionym na zewnętrzny klawisze reagują na start i stop (FA, FC). Komputer może więc uruchomić styl i narzucić tempo. Niesprawdzone na sprzęcie.
- Dokument nie podaje żadnego komunikatu do wyboru stylu ani rejestracji. Przyjmujemy, że się nie da.
- Pełna lista brzmień z adresami: [voices.tsv](psr-e473/voices.tsv).

Model PSR-E473 potwierdził właściciel.

Co wysyła panel (nagranie z `psr-probe monitor`, klikane bez spisanej kolejności, więc przypisanie do przycisków jest częściowe):

| Zdarzenie | Komunikat | Uwagi |
|---|---|---|
| Gra na klawiaturze | nuty na kanale 1 | druga warstwa brzmienia na kanale 2 |
| Zmiana brzmienia | CC 0, CC 32 i program na kanale 1 lub 2 | nagrane adresy: bank 0/112, programy 1, 2 i 49 |
| Poziomy po zmianie | CC 7 i CC 91 | przychodzą około 0,1 s po zmianie brzmienia |
| Gałki | CC 74 (filtr) i CC 71 (rezonans) | naraz na kanałach 1 i 2 |
| Start i stop | FA i FC | |
| Typ pogłosu i chorusu | SysEx `F0 43 10 4C 02 01 00 …` oraz `02 01 20 …` | potwierdzone w Data List |
| Parametr drugiej warstwy | SysEx `F0 43 10 4C 08 01 0C …` | według XG czułość na siłę uderzenia; do potwierdzenia |

Osobne nagranie zmiany stylu (dwie zmiany, dwa razy start i stop):

- Numer stylu nie przychodzi. Widać tylko nowe tempo w zegarze MIDI (185, potem 130, potem 82 BPM) i czasem typ pogłosu.
- Start i stop stylu przychodzą jako FA i FC.
- Nuty akompaniamentu nie przychodzą, przynajmniej przy obecnych ustawieniach klawiszy.

Wniosek dla aplikacji: scena może sama zapamiętać brzmienia, poziomy i tempo, ale numer stylu trzeba wpisać ręcznie. Przywołanie rejestracji nie zostało sprawdzone osobno.

## Co bierzemy z Haze

| Element | Dziś | Co trzeba zrobić |
|---|---|---|
| Looper, perkusja, nagrywarka, WAV | `haze-dsp`: `practice.rs`, `recorder.rs` | Użyć bez zmian w algorytmach |
| Pogłos, delay, EQ | `haze-dsp`: `room.rs`, `fx.rs`, `filters.rs` | Użyć na wejściu stereo |
| Silnik audio | `engine.rs` sam tworzy gitarowy `Chain`, a wejście zamienia na mono | Wydzielić interfejs procesora i dodać wejście stereo |
| MIDI: transport, hotplug | `katana-midi`, szuka portu `KATANA` | Przenieść część ogólną do `haze-midi` |
| Kontrolery MIDI | `controller.rs` otwiera wszystkie porty poza Kataną, także PSR | Dodać wybór portów |
| Motyw, kontrolki, fonty | `katana-studio/ui` | Przenieść ogólne pliki do `haze-ui` |
| Aktualizacje | `update.rs`, nazwa Haze wpisana na stałe | Sparametryzować nazwą aplikacji |
| Testy obrazów UI | `snapshot.rs`, `tests/golden` | Ten sam mechanizm, osobne obrazy |

Modele wzmacniaczy, NAM, kolumny i mapy Katany zostają po stronie Haze.

## Układ kodu

```text
crates/
  haze-dsp        silnik audio (wspólny)
  haze-midi       porty, hotplug, wysyłanie i odbiór (nowy, wspólny)
  haze-ui         motyw, kontrolki, fonty Slint (nowy, wspólny)
  haze-link       współpraca dwóch aplikacji (nowy, wspólny)
  katana-core     Katana: dane
  katana-midi     Katana: protokół, używa haze-midi
  katana-studio   program haze
  psr-core        PSR: brzmienia, sceny, pliki MIDI, ocena gry (nowy)
  psr-midi        PSR: protokół, używa haze-midi (nowy)
  haze-keys       program haze-keys (nowy)
  psr-probe       test MIDI klawiszy (gotowy)
```

Reguły:

1. Crate wspólny nie importuje niczego z `katana-*` ani `psr-*`.
2. `katana-*` i `psr-*` nie importują się nawzajem.
3. `psr-core` nie zna UI, audio ani portów, więc testy działają bez klawiszy.
4. Kod trafia do crate'a wspólnego dopiero, gdy używają go obie aplikacje.

Reguły 1 i 2 pilnuje test czytający `cargo metadata`.

## Co bierzemy od innych

Haze ma licencję MIT, więc kod GPL i kod bez licencji można tylko oglądać, nie kopiować.

| Projekt | Licencja | Co daje |
|---|---|---|
| [bach-to-basics](https://github.com/gigliof/bach-to-basics) | MIT | Tryb czekania, ocena gry, podział na ręce, palcowanie, ćwiczenia. Przenosimy logikę i testy z TypeScriptu do `psr-core`, z zachowaniem noty o prawach autorskich |
| [midly](https://crates.io/crates/midly) | Unlicense | Czytanie i zapis plików MIDI; gotowa biblioteka Rust |
| [piano-trainer](https://github.com/ZaneH/piano-trainer) | MIT | Ćwiczenie gam i akordów |
| [yahaha](https://github.com/satoramoto-labs/yahaha) | MIT | Odtwarzanie stylów Yamahy; tylko jeśli kiedyś zechcemy własny akompaniament |
| [Neothesia](https://github.com/PolyMeilex/Neothesia) | GPL-3.0 | Wzór wyglądu spadających nut; bez kopiowania kodu |
| [psr-e473](https://github.com/bfbcsongs/psr-e473), [atril-piano](https://github.com/JESUSVIDAL2555/atril-piano) | brak | Tylko pomysły |

Edytora brzmień ani scen do PSR-E473 nie znaleziono, tę część piszemy sami. Skopiowane repozytorium `bach-to-basics` leży obok Haze, wersja `289b69a`.

## Funkcje

### Sounds: brzmienia

- Wyszukiwarka, kategorie, ulubione, tagi i ostatnio używane.
- Kliknięcie odgrywa brzmienie z komputera. Zmiana brzmienia pod palcami działa w osobnym trybie, w którym nuty odsyła komputer (Local Control).
- Warstwy i podział klawiatury w zakresie, na jaki pozwoli MIDI.
- Głośność, panorama, pogłos, chorus i inne parametry dopiero po potwierdzeniu, że klawisze na nie reagują.

### Scenes: rejestracje w aplikacji

- Scena to brzmienia, poziomy, efekty, tempo i notatka. Zapis w pliku JSON na komputerze.
- Setlisty, duży widok sceniczny, przełączanie klawiaturą komputera lub pedałem.
- Cofanie zmian i porównanie A/B.
- Sceny są niezależne od rejestracji z panelu PSR. Import i kopia tych z panelu tylko wtedy, gdy test sprzętu pokaże, że są dostępne.

### Learn: nauka

- Import plików MIDI, wybór ścieżki, podział na lewą i prawą rękę z ręczną poprawką.
- Spadające nuty i podświetlana klawiatura; zapis nutowy później.
- Tryb czekania: utwór stoi, aż zagrasz właściwy dźwięk.
- Jedna ręka gra z aplikacji, drugą grasz ty.
- Pętla fragmentu, zwalnianie bez zmiany wysokości i automatyczne przyspieszanie po czystych przejściach.
- Ocena: trafione, pominięte i dodatkowe nuty, za wcześnie lub za późno, równość dynamiki.
- Najsłabsze takty wracają same w kolejnych sesjach.

### Practice: ćwiczenie

- Rozgrzewka, gamy, pasaże, akordy z przewrotami, progresje.
- Rozpoznawanie akordów na żywo.
- Ćwiczenie słuchu i czytania nut.
- Metronom, perkusja i looper z silnika Haze.
- Dziennik: czas, tempo i postęp. Dane zostają na komputerze.

### Record: nagrywanie

- Równoczesny zapis MIDI i dźwięku z USB.
- Bufor ostatnich minut MIDI: pomysł da się zapisać po zagraniu.
- Eksport MIDI i WAV.

Poza zakresem: własny syntezator, sklep z utworami, konto w chmurze, tworzenie stylów Yamahy. Aplikacja nie zawiera cudzych utworów bez licencji.

## Współpraca obu aplikacji

Każda działa sama. Połączenie włącza się, gdy obie są uruchomione.

| Funkcja | Działanie |
|---|---|
| Wspólny transport | Start, stop, tempo, metrum i pozycja; jedna aplikacja prowadzi, druga podąża |
| Wspólna sesja | Jeden folder: ścieżki gitary, ścieżki klawiszy, MIDI, tempo |
| Wspólny utwór | Setlista może wskazać preset Haze i scenę Keys; zmiana w jednej przełącza drugą |
| Podział urządzeń | Port PSR należy do Keys; w Haze służy jako kontroler tylko po włączeniu |
| Tonacja i akord | Keys przekazuje rozpoznany akord, Haze pokazuje pasującą skalę na gryfie |

Technicznie:

- Lokalne gniazdo: Unix socket na Linuksie i macOS, named pipe na Windows. Bez sieci.
- Wiadomości tylko przy zmianie, bez odpytywania.
- Start podaje się jako chwilę w niedalekiej przyszłości według zegara systemowego monotonicznego. Obie strony przeliczają ją na próbki.
- Protokół ma numer wersji i pomija nieznane pola. Przy niezgodnej wersji aplikacje działają osobno i pokazują komunikat.
- Zerwanie połączenia nie zatrzymuje dźwięku ani nagrania.
- Zapis w folderze sesji: każda aplikacja zmienia wyłącznie własne pliki, a wspólny opis sesji zapisuje strona prowadząca.

## Etapy

### 0. Porządek w gałęzi i test sprzętu

1. Zamknąć `studio-chain`. Ma niezatwierdzone zmiany w 71 plikach i 33 nowe pozycje, w tym w `app.rs`, `haze-dsp` i `katana-midi`. Wydzielanie wspólnego kodu przed ich zatwierdzeniem grozi konfliktami i utratą pracy.
2. Zrobione: Data List Yamahy, dane w `docs/psr-e473`.
3. Zrobione: mały program `psr-probe`: podgląd komunikatów z klawiszy oraz pojedyncze, udokumentowane testy wysyłania. Żadnego zgadywania SysEx.
4. Spisać tabelę: funkcja, komunikat, wysyła, odbiera, sprawdzone na sprzęcie.

**Gotowe, gdy:** każda funkcja z Sounds i Scenes ma w tabeli „tak” albo „nie”.

### 1. Wspólny fundament

1. `haze-midi` z ogólnej części `katana-midi`.
2. `haze-ui` z motywu i podstawowych kontrolek.
3. Interfejs procesora w `haze-dsp`; gitarowy `Chain` jako pierwsza implementacja.
4. Wejście stereo i 44,1 kHz.

Każdy punkt to osobny PR.

**Gotowe, gdy:** testy Haze przechodzą, render offline przed zmianą i po niej jest identyczny co do próbki, a obrazy UI są bez różnic.

### 2. Pierwsza używalna wersja: Sounds i Scenes

Okno, wykrywanie klawiszy, ponowne łączenie, przeglądarka brzmień, sceny, setlisty.

**Gotowe, gdy:** można zagrać cały set, zmieniając sceny z aplikacji, a odłączenie i podłączenie USB nie wymaga restartu.

### 3. Learn

Odtwarzacz plików MIDI, spadające nuty, tryb czekania, pętla, ręce osobno, ocena.

Przed resztą etapu: prototyp samych spadających nut i pomiar CPU. To największe ryzyko wydajności, bo renderer działa na procesorze.

**Gotowe, gdy:** ocena przechodzi testy na nagranych plikach MIDI z celowymi błędami, a jeden utwór da się przećwiczyć od początku do końca.

### 4. Practice i Record

Ćwiczenia, akordy, dziennik, bufor MIDI, nagrywanie dźwięku z USB, looper i perkusja.

**Gotowe, gdy:** 30 minut nagrania nie ma zgubionych próbek, a MIDI i dźwięk zgadzają się na początku i na końcu.

### 5. Współpraca z Haze

`haze-link`, wspólny transport, sesja, setlista, akord na gryfie.

**Gotowe, gdy:** wspólne nagranie gitary i klawiszy jest równe po 10 minutach, a zamknięcie dowolnej aplikacji nie przerywa drugiej.

### 6. Wydanie

Paczki na Linuksa, Windows i macOS, ikona, instalator, aktualizacje, README. Pierwsze wydanie oznaczone jako beta, z testem na sprzęcie tylko na Linuksie.

Etapy 2 i 3 można prowadzić równolegle po etapie 1. Nauka potrzebuje tylko nut, więc nie zależy od wyniku testu SysEx.

## Koszt i limity

Cele do sprawdzenia, nie wyniki pomiarów:

| Miara | Cel |
|---|---|
| Procesor w bezczynności | około 0%, zero odświeżeń |
| Procesor przy spadających nutach, 60 kl./s, 1280×800 | poniżej 15% jednego rdzenia |
| Pamięć bez załadowanego audio | poniżej 120 MB RSS |
| Kontekst GPU | brak |
| Nuta z klawiszy do podświetlenia | poniżej 20 ms |

- Animacja działa tylko podczas odtwarzania i tylko w widocznym oknie.
- Przy przekroczeniu limitu CPU: najpierw odświeżanie samego obszaru nut, potem 30 kl./s. Bez przechodzenia na GL.
- Silnik audio startuje dopiero przy looperze, perkusji lub nagrywaniu.

## Ryzyka

| Ryzyko | Odpowiedź |
|---|---|
| PSR udostępnia mało parametrów po MIDI | Sceny obejmują tylko potwierdzone parametry; Learn i Practice zostają pełne |
| Klawisze mają 44,1 kHz, Haze domyślnie 48 kHz | Keys pracuje w 44,1 kHz; przeliczanie próbek przy wspólnym eksporcie |
| Dwie karty dźwiękowe mają różne zegary i z czasem się rozjeżdżają | Pomiar dryfu w etapie 4, korekta przy zapisie sesji |
| Dźwięk z komputera wraca przez USB do nagrania | Test pętli zwrotnej w etapie 0, ostrzeżenie przed nagraniem |
| Windows może nie pozwolić obu aplikacjom otworzyć tego samego portu MIDI | Jeden właściciel portu; zdarzenia dla drugiej aplikacji przez `haze-link` |
| Zmiana wspólnego kodu psuje drugą aplikację | CI buduje i testuje obie przy każdym PR |
| Dwie aplikacje spowalniają rozwój Haze | Learn i Sounds to osobne, małe wydania; `haze-link` dopiero, gdy Keys samo jest przydatne |

## Testy

- `psr-core`: testy jednostkowe scen, plików MIDI i oceny gry.
- `psr-midi`: udawane klawisze przez interfejs `Link`, tak jak dziś w `katana-midi`.
- `haze-dsp`: porównanie próbka po próbce, testy czasu rzeczywistego, wejście stereo.
- UI: obrazy wzorcowe osobno dla obu programów.
- `haze-link`: dwa procesy, zerwanie połączenia, niezgodna wersja, spóźniony start.
- Sprzęt: ręczna lista kontrolna przed wydaniem.

## Pierwszy krok

`psr-core`: gotowe (24 grudnia 2026). Pliki MIDI, tryby słuchania, czekania i grania razem, ocena gry, trener tempa, podział na ręce i lista 820 brzmień. Od 25 grudnia także nazwy akordów (`chord.rs`) i proponowane palce (`fingers.rs`). Nie sprawdzone z klawiszami.

Podział na ręce: plik z dwiema ścieżkami dzielimy po ścieżkach. Jedną ścieżkę dzielimy po wysokości nut, więc zdarzają się błędy: co najmniej 192 z 203 nut Menueta G-dur trafia do właściwej ręki, w utworach losowych średnio 92–100%. Rękę dla nuty można zamienić w oknie Nauki („Zmień ręce”).

`haze-keys`: druga wersja okna działa (25 grudnia 2026). Strony:

- Graj: 71 gotowych zestawów i 820 brzmień z ulubionymi, do trzech warstw (główne, dual, lewa ręka) z oktawą, granicą podziału i 8 gałkami na warstwę, własne zestawy, 13 rytmów z metronomem, nagrywanie do pliku MIDI i WAV, zachowanie ostatnich minut gry, looper MIDI, cofanie, porównanie A/B, nazwa granego akordu, gałki panelu, transpozycja.
- Sceny: zestawy brzmień ułożone w listy na występ, zmiana klawiaturą komputera lub pedałem.
- Ćwiczenia: gamy, pasaże, akordy z przewrotami i kadencje w 12 tonacjach, zagadki ze słuchu i z nut, dziennik.
- Utwory: 35 wbudowanych w pięciu grupach i własne pliki MIDI. „Lulajże, Jezuniu” i „Wśród nocnej ciszy” pochodzą z zapisu ABC, reszta nowych melodii jest spisana z pamięci i nieodsłuchana. Usunięty własny utwór trafia do `songs/kosz`.
- Nauka: kroki po 4 takty (prawa, lewa, obie ręce), powrót najsłabszych taktów po przerwie, ocena równości, spóźnień i dynamiki, podpowiadane palce.
- Ustawienia: jedna tabela w `settings.rs`, strona rysuje się z niej sama.

 Pliki wyglądu Haze są na razie brane po ścieżce z `crates/katana-studio/ui`, więc zmiana tych plików zmienia też Haze Keys. Wspólne `haze-ui` czeka na zamknięcie `studio-chain`.

Zmierzone na PSR-E473 przez nagranie dźwięku z USB: odliczanie, granie piosenki, brzmienie z trzech warstw, tryb czekania z klawiszami z ekranu, perkusja i każdy z 71 zestawów (test `every_ready_sound`, najcichszy −30 dB, najgłośniejszy −13 dB). Działają też CC73 (atak), CC72 (zanik) i RPN 1 (strojenie). Nuta wysłana tuż po wyłączeniu Local Control przepada, po 10 ms już gra, więc aplikacja czeka 30 ms. Rodzaj pogłosu i chorusu (XG SysEx) nie był mierzony. Test: `cargo test -p haze-keys -- --ignored on_the_real_keyboard` (gra na głos).

Słuchanie na komputerze: dźwięk z USB Yamahy idzie na domyślne wyjście systemu, więc słuchawki wybiera się w mikserze systemu, a gałkę VOLUME na Yamasze skręca do zera. Zmierzone na PSR-E473: nuta C4 wychodzi na wyjściu komputera, 0 zgubionych ramek w 20 s, około 1,6% jednego rdzenia. Opóźnienie 14,9 ms jest obliczone z buforów, nie zmierzone. Test: `cargo test --release -p haze-keys -- --ignored the_real_sound`.

Koszt: 40–45 MB RSS, 0% CPU w spoczynku. Klatka w trakcie piosenki: mediana 1,5 ms przy 1360x860 i 2,5 ms przy 1904x1030 (`haze-keys --png plik.png --scene play --bench`).

Do sprawdzenia: nauka z klawiszami naciskanymi na Yamasze, gałki panelu, looper i pedał na instrumencie, wybór pliku w Windows i macOS oraz wybór brzmienia, gdy na Yamasze gra styl. W jednej próbie z grającym stylem instrument całkiem ucichł, dopóki aplikacja trzymała wybrane brzmienie.

Instalacja: `packaging/install-keys.sh`. Wygląd okna pilnuje test `golden`.

Następne: poprawki po pierwszej lekcji, odsłuchanie melodii spisanych z pamięci, zapis nutowy w lekcji, aktualizacje, wspólne `haze-ui`, współpraca z Haze.
