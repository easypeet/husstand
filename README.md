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
show: [forfalt, idag, uke, aktiv]   # også: senere, uten
ask_who: true                       # spør hvem som gjorde det, for felles skjerm
private: false                      # vis egne private lister
add: true                           # felt for å legge til
```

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
