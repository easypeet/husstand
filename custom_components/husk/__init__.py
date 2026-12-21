"""Husk: felles gjøremål og kalender for husstanden."""

from __future__ import annotations

from pathlib import Path

import probatio as vol

from homeassistant.components.frontend import add_extra_js_url
from homeassistant.components.http import StaticPathConfig
from homeassistant.const import Platform
from homeassistant.core import Event, HomeAssistant, ServiceCall, ServiceResponse, SupportsResponse
from homeassistant.exceptions import ServiceValidationError
from homeassistant.helpers import config_validation as cv
from homeassistant.helpers.aiohttp_client import async_get_clientsession
from homeassistant.helpers.typing import ConfigType
from homeassistant.loader import async_get_integration

from . import patience, voice, websocket
from .api import HuskApi, HuskError, user_of
from .const import ACTION_PREFIX, CARD_URL, CONF_PAUSE, CONF_TOKEN, CONF_URL, DEFAULT_PAUSE, DOMAIN
from .coordinator import HuskCoordinator, HuskEntry

PLATFORMS = [Platform.CALENDAR, Platform.SENSOR, Platform.TODO]
# Samtaleagenten er et tillegg. Feiler den, skal lister og kalender virke likevel.
EXTRA_PLATFORMS = [Platform.CONVERSATION]
CONFIG_SCHEMA = cv.config_entry_only_config_schema(DOMAIN)


async def async_setup(hass: HomeAssistant, config: ConfigType) -> bool:
    """Det som bare skal gjøres én gang."""
    voice.async_register(hass)
    websocket.async_register(hass)

    card = Path(__file__).parent / "www" / "husk-card.js"
    await hass.http.async_register_static_paths([StaticPathConfig(CARD_URL, str(card), False)])
    version = (await async_get_integration(hass, DOMAIN)).version
    add_extra_js_url(hass, f"{CARD_URL}?v={version}")

    async def handle(call: ServiceCall) -> ServiceResponse:
        entries = hass.config_entries.async_loaded_entries(DOMAIN)
        if not entries:
            raise ServiceValidationError("Husk er ikke klar ennå")
        path = "quick" if call.service == "add" else "voice/done"
        return await entries[0].runtime_data.act("POST", path, {"text": call.data["text"]}, user_of(call.context))

    for name in ("add", "done"):
        hass.services.async_register(
            DOMAIN,
            name,
            handle,
            schema=vol.Schema({vol.Required("text"): cv.string}),
            supports_response=SupportsResponse.OPTIONAL,
        )
    return True


async def async_setup_entry(hass: HomeAssistant, entry: HuskEntry) -> bool:
    """Koble til Husk."""
    api = HuskApi(hass, async_get_clientsession(hass), entry.data[CONF_URL], entry.data[CONF_TOKEN])
    coordinator = HuskCoordinator(hass, entry, api)
    await coordinator.async_config_entry_first_refresh()
    entry.runtime_data = coordinator
    patience.async_apply(float(entry.options.get(CONF_PAUSE, DEFAULT_PAUSE)))
    await _async_register_users(hass, api)
    await voice.async_install_sentences(hass)
    await hass.config_entries.async_forward_entry_setups(entry, PLATFORMS)
    try:
        await hass.config_entries.async_forward_entry_setups(entry, EXTRA_PLATFORMS)
        loaded = [*PLATFORMS, *EXTRA_PLATFORMS]
    except Exception:  # noqa: BLE001 - et tillegg skal aldri ta ned resten
        coordinator.logger.exception("Samtaleagenten kunne ikke startes. Resten av Husk virker som før")
        loaded = PLATFORMS
    hass.data.setdefault(DOMAIN, {})[entry.entry_id] = loaded

    async def pressed(event: Event) -> None:
        """«Gjort»-knappen i et varsel på telefonen."""
        action = str(event.data.get("action", ""))
        if not action.startswith(ACTION_PREFIX):
            return
        task_id = action.removeprefix(ACTION_PREFIX)
        if task_id.isdecimal():
            try:
                await coordinator.act("POST", f"tasks/{task_id}/done", {}, user_of(event.context))
            except HuskError as err:
                coordinator.logger.warning("Kunne ikke huke av fra varsel: %s", err)

    entry.async_on_unload(hass.bus.async_listen("mobile_app_notification_action", pressed))
    return True


async def _async_register_users(hass: HomeAssistant, api: HuskApi) -> None:
    """Gjør alle i husstanden kjent for Husk, så de kan velges under «Hvem gjorde det?».

    Husk oppretter en person første gang den hører fra dem. Uten dette mangler de som
    ennå ikke har åpnet Husk selv.
    """
    for user in await hass.auth.async_get_users():
        if user.system_generated or not user.is_active:
            continue
        try:
            await api.call("GET", "rev", user_id=user.id)
        except HuskError:
            return


async def async_unload_entry(hass: HomeAssistant, entry: HuskEntry) -> bool:
    """Koble fra."""
    patience.async_restore()
    return await hass.config_entries.async_unload_platforms(entry, hass.data.get(DOMAIN, {}).pop(entry.entry_id, PLATFORMS))


async def async_remove_entry(hass: HomeAssistant, entry: HuskEntry) -> None:
    """Rydd opp."""
    await voice.async_remove_sentences(hass)
