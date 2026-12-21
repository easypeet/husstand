"""Når den vanlige tolkingen er usikker, spør en språkmodell gjennom «AI Task» i Home Assistant."""

from __future__ import annotations

import asyncio
from datetime import date
import logging
from typing import Any

import probatio as vol

from homeassistant.core import Context, HomeAssistant
from homeassistant.exceptions import HomeAssistantError
from homeassistant.helpers import selector

_LOGGER = logging.getLogger(__name__)
_DAYS = ["mandag", "tirsdag", "onsdag", "torsdag", "fredag", "lørdag", "søndag"]
TIMEOUT = 12

_TEXT = selector.TextSelector()
STRUCTURE = vol.Schema(
    {
        vol.Required("title", description="Hva som skal gjøres, kort, på norsk, uten dato, tid eller liste. Stor forbokstav."): _TEXT,
        vol.Required("date", description="Frist som ÅÅÅÅ-MM-DD. For en hel periode (en måned, en uke, «i påsken»): siste dag i perioden. Tom hvis ingen tid er nevnt."): _TEXT,
        vol.Required("start", description="Første dag det kan gjøres, ÅÅÅÅ-MM-DD, når det er en periode (f.eks. 2027-01-01 for «i januar»). Ellers tom."): _TEXT,
        vol.Required("time", description="Klokkeslett TT:MM hvis nevnt, ellers tom."): _TEXT,
        vol.Required("repeat", description="Gjentakelse som RRULE uten «RRULE:», f.eks. FREQ=WEEKLY;BYDAY=MO eller FREQ=MONTHLY;BYMONTHDAY=15 eller FREQ=YEARLY;BYMONTH=5. Tom hvis den ikke gjentas."): _TEXT,
        vol.Required("after_done", description="Sann bare hvis neste gang regnes fra når den sist ble gjort («14 dager etter at den ble gjort»)."): selector.BooleanSelector(),
        vol.Required("list", description="Navnet på lista, nøyaktig som i oppgitt liste, eller tom."): _TEXT,
        vol.Required("kind", description="«event» for en avtale som skjer på et tidspunkt (tannlege, møte, bursdag), ellers «task»."): _TEXT,
    }
)


def entity(hass: HomeAssistant) -> str | None:
    """Den foretrukne AI Task-entiteten, eller den første som finnes."""
    try:
        from homeassistant.components.ai_task.const import DATA_PREFERENCES  # noqa: PLC0415

        if (prefs := hass.data.get(DATA_PREFERENCES)) and prefs.gen_data_entity_id:
            return prefs.gen_data_entity_id
    except ImportError:
        return None
    ids = hass.states.async_entity_ids("ai_task")
    return ids[0] if ids else None


def instructions(text: str, today: date, lists: list[str]) -> str:
    """Oppgaven til språkmodellen."""
    return (
        f"I dag er {_DAYS[today.weekday()]} {today.isoformat()}. Datoer i fortiden betyr neste gang de kommer.\n"
        "Du hjelper en norsk familie med en felles huskeliste. Gjør om det som ble sagt til en oppgave.\n"
        "Teksten kommer fra talegjenkjenning og kan ha feil. Rett åpenbare hørselsfeil i tittelen, men ikke finn på noe.\n"
        "Ord som «legg til», «husk at», «vi må» og navnet på lista er ikke en del av tittelen.\n"
        "Høytider: jul = 24.–26. desember, påske og pinse etter kalenderen, sommerferien = juli, høstferien = uke 40, vinterferien = uke 8.\n"
        f"Listene som finnes: {', '.join(lists) or 'Felles'}. «Julie sin liste» betyr lista til Julie.\n"
        "Velg ingen liste hvis ingen er nevnt.\n\n"
        f"Det som ble sagt: «{text}»"
    )


async def async_interpret(hass: HomeAssistant, text: str, today: date, lists: list[str], context: Context | None) -> dict[str, Any] | None:
    """Spør språkmodellen. Gir None hvis det ikke går, så den vanlige tolkingen brukes."""
    if not (entity_id := entity(hass)):
        return None
    from homeassistant.components.ai_task import async_generate_data  # noqa: PLC0415

    try:
        async with asyncio.timeout(TIMEOUT):
            result = await async_generate_data(
                hass,
                task_name="Husk: tolk det som ble sagt",
                entity_id=entity_id,
                instructions=instructions(text, today, lists),
                structure=STRUCTURE,
                context=context,
            )
    except (HomeAssistantError, TimeoutError, vol.Invalid) as err:
        _LOGGER.info("Språkmodellen svarte ikke, bruker vanlig tolking: %s", err)
        return None
    data = result.data
    if not isinstance(data, dict):
        return None
    hint = {k: v for k, v in data.items() if v not in ("", None)}
    if data.get("after_done") is not None:
        hint["after_done"] = bool(data["after_done"])
    _LOGGER.debug("Tolket «%s» som %s", text, hint)
    return hint
