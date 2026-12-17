# Husk – felles gjøremål og kalender for Home Assistant

- **Appen** (`husk/`): liten server i Rust med SQLite og nettside på norsk. Bruker rundt 5 MB minne.
- **Integrasjonen** (`custom_components/husk/`): gjøremålslister, kalender, sensorer, tale og dashboardkort.

## Installere

**Appen:** Innstillinger → Apper → Installer app → ⋮ → Repositories → legg til `https://github.com/easypeet/husstand`,
og installer **Husk**. Første gang bygges den på maskinen din, og det kan ta 10–20 minutter på en Home Assistant Green.

**Integrasjonen:** HACS → ⋮ → Custom repositories → `https://github.com/easypeet/husstand`, type *Integration*.
Last ned, start Home Assistant på nytt, og legg til **Husk** når den dukker opp under Enheter og tjenester.

## Dashboardkort

```yaml
type: custom:husk-card
title: Husk
show: [forfalt, idag, uke, aktiv, neste]   # også: senere, uten
next: 4                             # hvor mange «Kommer» (neste) skal vise
ask_who: true                       # spør hvem som gjorde det, for felles skjerm
hide_users: [IPad]                  # navn som ikke skal kunne velges, f.eks. nettbrettets bruker
private: false                      # vis egne private lister
add: true                           # felt for å legge til
mic: true                           # mikrofonknapp ved siden av feltet
pipeline: preferred                 # assistenten mikrofonen bruker: preferred, last_used eller en id
```

Trykk på en oppgave for å se notatene, når den sist ble gjort, og for å hoppe over den denne gangen.

Kortet er laget for å leses i forbifarten. Hver oppgave får et ikon ut fra ordene i tittelen, og farge etter
hvor mye det haster: rødt over fristen, oransje i dag eller med to dager igjen, gult denne uka eller når
mesteparten av tiden har gått. Er kortet bredt nok, står «Kommer» i en egen kolonne til høyre.

### Mikrofon uten «husk å»

Integrasjonen har en egen samtaleagent, **Husk** (`conversation.husk`), som legger til alt den hører.
Lag en assistent under Innstillinger → Taleassistenter med norsk tale-til-tekst og **Husk** som samtaleagent,
og sett id-en dens som `pipeline` i kortet. Da holder det å trykke på mikrofonen og si
«tannlegen tredje mars klokka fjorten». Agenten forstår også «jeg har vannet plantene» og «hva må vi gjøre i dag?».

## Tale

Assist må bruke norsk bokmål (`nb`). Da virker blant annet:

- «Legg til tannlegen 3. mars klokka 14»
- «Husk å vanne plantene hver onsdag»
- «Jeg har vannet plantene»
- «Hva må vi gjøre i dag?» / «… denne uka?»
- «Hva har vi glemt?»

Ingen språkmodell trengs. Har du koblet Assist til en, får den de samme handlingene som verktøy.

## Utvikling

```sh
cd frontend && npm install && npm run build     # nettsiden havner i husk/dist
cd husk && cargo test && cargo build --release
HUSK_DB=/tmp/husk.db HUSK_DEV_USER=Test target/release/husk
pip install pytest-homeassistant-custom-component && pytest
```
