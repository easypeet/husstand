"""Oppsett av Husk."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

import probatio as vol

from homeassistant.config_entries import ConfigEntry, ConfigFlow, ConfigFlowResult, OptionsFlowWithReload
from homeassistant.core import callback
from homeassistant.helpers import selector
from homeassistant.helpers.aiohttp_client import async_get_clientsession
from homeassistant.helpers.service_info.hassio import HassioServiceInfo

from .api import HuskApi, HuskAuthError, HuskError
from .const import CONF_PAUSE, CONF_SMART, CONF_TOKEN, CONF_URL, DEFAULT_PAUSE, DOMAIN


class HuskConfigFlow(ConfigFlow, domain=DOMAIN):
    """Finner appen av seg selv, eller tar imot adresse og token."""

    VERSION = 1

    @staticmethod
    @callback
    def async_get_options_flow(config_entry: ConfigEntry) -> HuskOptionsFlow:
        """Innstillinger for tale."""
        return HuskOptionsFlow()

    def __init__(self) -> None:
        self._found: dict[str, str] = {}

    async def _check(self, data: Mapping[str, str]) -> str | None:
        api = HuskApi(self.hass, async_get_clientsession(self.hass), data[CONF_URL], data[CONF_TOKEN])
        try:
            await api.call("GET", "rev")
        except HuskAuthError:
            return "invalid_auth"
        except HuskError:
            return "cannot_connect"
        return None

    async def async_step_user(self, user_input: dict[str, Any] | None = None) -> ConfigFlowResult:
        """Manuelt oppsett."""
        if self._async_current_entries():
            return self.async_abort(reason="already_configured")
        errors: dict[str, str] = {}
        if user_input is not None:
            if error := await self._check(user_input):
                errors["base"] = error
            else:
                return self.async_create_entry(title="Husk", data=user_input)
        schema = vol.Schema({vol.Required(CONF_URL): str, vol.Required(CONF_TOKEN): str})
        return self.async_show_form(
            step_id="user",
            data_schema=self.add_suggested_values_to_schema(schema, user_input or {}),
            errors=errors,
        )

    async def async_step_hassio(self, discovery_info: HassioServiceInfo) -> ConfigFlowResult:
        """Appen meldte seg selv gjennom Supervisor."""
        c = discovery_info.config
        self._found = {CONF_URL: f"http://{c['host']}:{c['port']}", CONF_TOKEN: c["token"]}
        if entries := self._async_current_entries():
            return self.async_update_reload_and_abort(
                entries[0], data=self._found, reason="already_configured", reload_even_if_entry_is_unchanged=False
            )
        await self.async_set_unique_id(discovery_info.uuid)
        return await self.async_step_confirm()

    async def async_step_confirm(self, user_input: dict[str, Any] | None = None) -> ConfigFlowResult:
        """Bekreft funnet app."""
        errors: dict[str, str] = {}
        if user_input is not None:
            if error := await self._check(self._found):
                errors["base"] = error
            else:
                return self.async_create_entry(title="Husk", data=self._found)
        self._set_confirm_only()
        return self.async_show_form(step_id="confirm", errors=errors)

    async def async_step_reauth(self, entry_data: Mapping[str, Any]) -> ConfigFlowResult:
        """Tokenet gjelder ikke lenger."""
        return await self.async_step_reauth_confirm()

    async def async_step_reauth_confirm(self, user_input: dict[str, Any] | None = None) -> ConfigFlowResult:
        """Be om nytt token."""
        entry = self._get_reauth_entry()
        errors: dict[str, str] = {}
        if user_input is not None:
            data = {**entry.data, **user_input}
            if error := await self._check(data):
                errors["base"] = error
            else:
                return self.async_update_reload_and_abort(entry, data=data)
        return self.async_show_form(
            step_id="reauth_confirm", data_schema=vol.Schema({vol.Required(CONF_TOKEN): str}), errors=errors
        )


class HuskOptionsFlow(OptionsFlowWithReload):
    """Hvor lenge Assist venter, og om en språkmodell kan hjelpe til."""

    async def async_step_init(self, user_input: dict[str, Any] | None = None) -> ConfigFlowResult:
        """Én side med innstillinger."""
        if user_input is not None:
            return self.async_create_entry(data=user_input)
        schema = vol.Schema(
            {
                vol.Required(CONF_PAUSE, default=DEFAULT_PAUSE): selector.NumberSelector(
                    selector.NumberSelectorConfig(min=0.7, max=3.0, step=0.1, unit_of_measurement="s", mode=selector.NumberSelectorMode.SLIDER)
                ),
                vol.Required(CONF_SMART, default=True): selector.BooleanSelector(),
            }
        )
        return self.async_show_form(step_id="init", data_schema=self.add_suggested_values_to_schema(schema, self.config_entry.options))
