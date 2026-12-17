"""Egen samtaleagent: det som sies, blir lagt til i Husk.

Brukes av mikrofonknappen på dashboardkortet. Lag en assistent med denne agenten,
så holder det å si «tannlegen tredje mars klokka fjorten», uten «husk å» først.
"""

from __future__ import annotations

import re
from typing import Literal, override

from homeassistant.components import conversation
from homeassistant.const import MATCH_ALL
from homeassistant.core import HomeAssistant
from homeassistant.helpers import intent
from homeassistant.helpers.entity_platform import AddConfigEntryEntitiesCallback

from . import voice
from .api import HuskError, user_of
from .coordinator import HuskCoordinator, HuskEntity, HuskEntry

PARALLEL_UPDATES = 0

# Det folk sier av gammel vane foran selve oppgaven.
_PREFIX = re.compile(
    r"^(?:(?:kan du|vær så snill(?: og| å)?)\s+)?"
    r"(?:legg (?:til|inn)|husk(?: å| at| på)?|noter(?: at| å)?|(?:minn|påminn) (?:meg|oss) (?:på|om)(?: å| at)?)\s+",
    re.IGNORECASE,
)
_DONE = re.compile(
    r"^(?:nå har|(?:jeg|vi) har)\s+(?:(?:jeg|vi|nå)\s+)?(?P<a>.+)$|^(?P<b>.+?)\s+er\s+(?:gjort|ferdig|fikset|unnagjort)[.!]?$",
    re.IGNORECASE,
)
_AGENDA = re.compile(r"^hva\b", re.IGNORECASE)


async def async_setup_entry(
    hass: HomeAssistant, entry: HuskEntry, async_add_entities: AddConfigEntryEntitiesCallback
) -> None:
    """Sett opp agenten."""
    async_add_entities([HuskAgent(entry.runtime_data)])


class HuskAgent(HuskEntity, conversation.ConversationEntity):
    """Tar imot fri tekst og legger den til."""

    _attr_name = None
    _attr_icon = "mdi:microphone-plus"

    def __init__(self, coordinator: HuskCoordinator) -> None:
        super().__init__(coordinator, "agent")

    @property
    @override
    def supported_languages(self) -> list[str] | Literal["*"]:
        return MATCH_ALL

    async def _answer(self, text: str, user_id: str | None, context) -> str:
        api = self.coordinator.api
        if _AGENDA.match(text):
            period = "forfalt" if "glemt" in text.lower() else "uke" if re.search(r"\buk[ae]n?\b", text, re.I) else "idag"
            return (await api.call("GET", "voice/agenda", user_id=user_id, params={"period": period}))["speech"]
        if m := _DONE.match(text):
            r = await self.coordinator.act("POST", "voice/done", {"text": m["a"] or m["b"]}, user_id)
            return r["speech"]
        return await voice.async_add(self.hass, self.coordinator, _PREFIX.sub("", text, count=1), context)

    @override
    async def _async_handle_message(
        self, user_input: conversation.ConversationInput, chat_log: conversation.ChatLog
    ) -> conversation.ConversationResult:
        text = user_input.text.strip()
        try:
            speech = await self._answer(text, user_of(user_input.context), user_input.context) if text else "Jeg hørte ingenting."
        except HuskError as err:
            speech = f"{err}."
        chat_log.async_add_assistant_content_without_tools(
            conversation.AssistantContent(agent_id=user_input.agent_id, content=speech)
        )
        response = intent.IntentResponse(language=user_input.language)
        response.async_set_speech(speech)
        return conversation.ConversationResult(response=response, conversation_id=chat_log.conversation_id)
