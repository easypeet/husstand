"""Tale: intents som virker både med Assist sine faste setninger og med en språkmodell."""

from __future__ import annotations

import logging
from pathlib import Path
import re
from typing import override

import probatio as vol

from homeassistant.components.todo import DOMAIN as TODO_DOMAIN
from homeassistant.core import Context, HomeAssistant
from homeassistant.exceptions import HomeAssistantError
from homeassistant.helpers import intent

from homeassistant.util import dt as dt_util

from . import smart
from .api import HuskError, user_of
from .const import CONF_SMART, DOMAIN
from .coordinator import HuskCoordinator

_LOGGER = logging.getLogger(__name__)
_SHOPPING = re.compile(r"\s+(?:på|i|til)\s+(?:den\s+)?(?:handle|innkjøps|shopping)\s*-?\s*list(?:a|en|e)\s*[.!]?$", re.IGNORECASE)
_SHOPPING_ENTITY = "todo.shopping_list"


def _coordinator(hass: HomeAssistant) -> HuskCoordinator:
    entries = hass.config_entries.async_loaded_entries(DOMAIN)
    if not entries:
        raise intent.IntentHandleError("Husk er ikke klar")
    return entries[0].runtime_data


async def async_add(hass: HomeAssistant, coordinator: HuskCoordinator, text: str, context: Context | None) -> str:
    """Legg til fra fri tekst, og gi svaret som skal sies."""
    # «legg til melk på handlelista» skal fortsatt havne på den vanlige handlelista.
    if (m := _SHOPPING.search(text)) and hass.states.get(_SHOPPING_ENTITY):
        item = text[: m.start()].strip()
        item = item[:1].upper() + item[1:]
        await hass.services.async_call(
            TODO_DOMAIN,
            "add_item",
            {"entity_id": _SHOPPING_ENTITY, "item": item},
            blocking=True,
            context=context,
        )
        return f"{item} er lagt på handlelista."
    user = user_of(context)
    body: dict = {"text": text}
    if coordinator.config_entry.options.get(CONF_SMART, True) and smart.entity(hass):
        # Først den raske tolkingen. Bare når den er usikker, spør vi språkmodellen.
        dry = await coordinator.api.call("POST", "quick", {"text": text, "dry": True}, user_id=user)
        if dry.get("unsure"):
            hint = await smart.async_interpret(hass, text, dt_util.now().date(), dry.get("lists", []), context)
            if hint:
                body["hint"] = hint
    r = await coordinator.act("POST", "quick", body, user)
    return r["speech"]


class _Handler(intent.IntentHandler):
    """Felles for intents som tar fri tekst."""

    slot_schema = {vol.Required("text"): intent.non_empty_string}

    async def _run(self, obj: intent.Intent, text: str) -> str:
        raise NotImplementedError

    @override
    async def async_handle(self, intent_obj: intent.Intent) -> intent.IntentResponse:
        slots = self.async_validate_slots(intent_obj.slots)
        response = intent_obj.create_response()
        text = str(slots.get("text", {}).get("value", "")).strip()
        try:
            response.async_set_speech(await self._run(intent_obj, text))
        except HuskError as err:
            response.async_set_speech(f"{err}.")
        return response


class AddHandler(_Handler):
    """Legg til noe å huske."""

    intent_type = "HuskAdd"
    description = (
        "Add a household task, chore or appointment. Pass the user's own Norwegian words in `text`, including "
        "date, time, repetition and list, e.g. 'tannlegen 3. mars klokka 14', 'vanne plantene hver onsdag', "
        "'male huset i juni', 'vanne kaktus 14 dager etter forrige vanning'. Do not convert the dates yourself."
    )

    @override
    async def _run(self, obj: intent.Intent, text: str) -> str:
        return await async_add(obj.hass, _coordinator(obj.hass), text, obj.context)


class DoneHandler(_Handler):
    """Si at noe er gjort."""

    intent_type = "HuskDone"
    description = (
        "Mark a household task as done. Pass what was done in Norwegian in `text`, e.g. 'vannet plantene'. "
        "The server finds the matching task. If the reply asks which task was meant, ask the user."
    )

    @override
    async def _run(self, obj: intent.Intent, text: str) -> str:
        r = await _coordinator(obj.hass).act("POST", "voice/done", {"text": text}, user_of(obj.context))
        return r["speech"]


class AgendaHandler(_Handler):
    """Hva må gjøres?"""

    intent_type = "HuskAgenda"
    description = (
        "Read out household tasks and appointments. `period` is 'idag' (today, default), 'uke' (this week) "
        "or 'forfalt' (overdue only)."
    )
    slot_schema = {vol.Optional("period"): vol.In(["idag", "uke", "forfalt"])}

    @override
    async def async_handle(self, intent_obj: intent.Intent) -> intent.IntentResponse:
        slots = self.async_validate_slots(intent_obj.slots)
        period = slots.get("period", {}).get("value", "idag")
        response = intent_obj.create_response()
        try:
            r = await _coordinator(intent_obj.hass).api.call(
                "GET", "voice/agenda", user_id=user_of(intent_obj.context), params={"period": period}
            )
            response.async_set_speech(r["speech"])
        except HuskError as err:
            response.async_set_speech(f"{err}.")
        return response


def async_register(hass: HomeAssistant) -> None:
    """Registrer alle intents."""
    for handler in (AddHandler(), DoneHandler(), AgendaHandler()):
        intent.async_register(hass, handler)


def _target(hass: HomeAssistant) -> Path:
    return Path(hass.config.path("custom_sentences", "nb", "husk.yaml"))


async def async_install_sentences(hass: HomeAssistant) -> None:
    """Legg de norske setningene der Assist leser dem."""

    def copy() -> bool:
        source = (Path(__file__).parent / "sentences" / "nb.yaml").read_text(encoding="utf-8")
        target = _target(hass)
        if target.exists() and target.read_text(encoding="utf-8") == source:
            return False
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(source, encoding="utf-8")
        return True

    try:
        changed = await hass.async_add_executor_job(copy)
    except OSError as err:
        _LOGGER.warning("Kunne ikke lagre talesetningene: %s", err)
        return
    if changed:
        await _reload(hass)


async def _reload(hass: HomeAssistant) -> None:
    """Be Assist lese setningene på nytt. En feil her skal ikke stoppe resten."""
    if hass.services.has_service("conversation", "reload"):
        try:
            await hass.services.async_call("conversation", "reload", {}, blocking=True)
        except (HomeAssistantError, OSError) as err:
            _LOGGER.warning("Talesetningene virker først etter omstart: %s", err)


async def async_remove_sentences(hass: HomeAssistant) -> None:
    """Fjern setningene når integrasjonen slettes."""
    await hass.async_add_executor_job(lambda: _target(hass).unlink(missing_ok=True))
    await _reload(hass)
