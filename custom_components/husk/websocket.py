"""WebSocket-kommandoer for dashboardkortet. Alt gjøres som den innloggede brukeren."""

from __future__ import annotations

from typing import Any

import probatio as vol

from homeassistant.components import websocket_api
from homeassistant.core import HomeAssistant, callback

from .api import HuskError
from .const import DOMAIN
from .coordinator import HuskCoordinator


def _coordinator(hass: HomeAssistant) -> HuskCoordinator:
    if entries := hass.config_entries.async_loaded_entries(DOMAIN):
        return entries[0].runtime_data
    raise HuskError("Husk er ikke klar ennå")


async def _reply(connection: websocket_api.ActiveConnection, msg: dict[str, Any], work: Any) -> None:
    try:
        connection.send_result(msg["id"], await work)
    except HuskError as err:
        connection.send_error(msg["id"], "husk", str(err))


@websocket_api.websocket_command({vol.Required("type"): "husk/state"})
@websocket_api.async_response
async def ws_state(hass: HomeAssistant, connection: websocket_api.ActiveConnection, msg: dict[str, Any]) -> None:
    """Lister og oppgaver brukeren har tilgang til."""

    async def work() -> Any:
        return await _coordinator(hass).api.call("GET", "state", user_id=connection.user.id)

    await _reply(connection, msg, work())


@websocket_api.websocket_command(
    {
        vol.Required("type"): "husk/act",
        vol.Required("task_id"): int,
        vol.Required("action"): vol.In(["done", "undo", "skip"]),
        vol.Optional("due"): vol.Any(str, None),
        vol.Optional("by"): vol.Any(int, None),
    }
)
@websocket_api.async_response
async def ws_act(hass: HomeAssistant, connection: websocket_api.ActiveConnection, msg: dict[str, Any]) -> None:
    """Huk av, angre eller hopp over."""

    async def work() -> Any:
        return await _coordinator(hass).act(
            "POST",
            f"tasks/{msg['task_id']}/{msg['action']}",
            {"due": msg.get("due"), "by": msg.get("by")},
            connection.user.id,
        )

    await _reply(connection, msg, work())


@websocket_api.websocket_command({vol.Required("type"): "husk/quick", vol.Required("text"): str})
@websocket_api.async_response
async def ws_quick(hass: HomeAssistant, connection: websocket_api.ActiveConnection, msg: dict[str, Any]) -> None:
    """Legg til med vanlig tekst."""

    async def work() -> Any:
        return await _coordinator(hass).act("POST", "quick", {"text": msg["text"]}, connection.user.id)

    await _reply(connection, msg, work())


_DATE = vol.Any(None, vol.Match(r"^\d{4}-\d{2}-\d{2}(T\d{2}:\d{2})?$"))


@websocket_api.websocket_command(
    {
        vol.Required("type"): "husk/update",
        vol.Required("task_id"): int,
        vol.Optional("title"): vol.All(str, vol.Length(min=1, max=200)),
        vol.Optional("notes"): vol.All(str, vol.Length(max=2000)),
        vol.Optional("due"): _DATE,
        vol.Optional("start"): _DATE,
        vol.Optional("list_id"): int,
    }
)
@websocket_api.async_response
async def ws_update(hass: HomeAssistant, connection: websocket_api.ActiveConnection, msg: dict[str, Any]) -> None:
    """Endre tittel, frist, notater eller liste."""
    body = {k: msg[k] for k in ("title", "notes", "due", "start", "list_id") if k in msg}

    async def work() -> Any:
        return await _coordinator(hass).act("PATCH", f"tasks/{msg['task_id']}", body, connection.user.id)

    await _reply(connection, msg, work())


@websocket_api.websocket_command({vol.Required("type"): "husk/delete", vol.Required("task_id"): int})
@websocket_api.async_response
async def ws_delete(hass: HomeAssistant, connection: websocket_api.ActiveConnection, msg: dict[str, Any]) -> None:
    """Slett en oppgave for godt."""

    async def work() -> Any:
        await _coordinator(hass).act("DELETE", f"tasks/{msg['task_id']}", None, connection.user.id)
        return {"ok": True}

    await _reply(connection, msg, work())


@websocket_api.websocket_command({vol.Required("type"): "husk/subscribe"})
@callback
def ws_subscribe(hass: HomeAssistant, connection: websocket_api.ActiveConnection, msg: dict[str, Any]) -> None:
    """Si fra når noe er endret, så kortet kan hente på nytt."""
    try:
        coordinator = _coordinator(hass)
    except HuskError as err:
        connection.send_error(msg["id"], "husk", str(err))
        return

    @callback
    def changed() -> None:
        connection.send_message(
            websocket_api.event_message(msg["id"], {"ok": coordinator.last_update_success})
        )

    connection.subscriptions[msg["id"]] = coordinator.async_add_listener(changed)
    connection.send_result(msg["id"])


@callback
def async_register(hass: HomeAssistant) -> None:
    """Registrer kommandoene."""
    for command in (ws_state, ws_act, ws_quick, ws_update, ws_delete, ws_subscribe):
        websocket_api.async_register_command(hass, command)
