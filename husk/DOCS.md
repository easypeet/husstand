# Husk

Felles gjøremål og kalender for husstanden.

## Komme i gang

1. Start appen, og slå på «Vis i sidefeltet».
2. Installer integrasjonen **Husk** (se README i repoet) og start Home Assistant på nytt.
3. Home Assistant finner Husk av seg selv under Innstillinger → Enheter og tjenester. Trykk **Legg til**.

## Skriv eller si det som det er

| Du skriver | Husk forstår |
| --- | --- |
| tannlegen 3. mars kl. 14 | avtale med klokkeslett |
| vanne plantene hver onsdag | fast ukedag |
| vaske badet annenhver fredag | annenhver uke |
| kalke plenen hvert år i april | hele måneden, hvert år |
| male huset i juni | hele måneden, én gang |
| vanne kaktus 14 dager etter forrige vanning | teller fra sist den ble gjort |
| rake løv på lista hage i oktober | egen liste |

## Data

Alt ligger i `/data/husk.db` og følger med i sikkerhetskopiene til Home Assistant.
Private lister vises bare for eieren, og blir aldri entiteter i Home Assistant.
