"""Henter felles lister og oppgaver fra Husk."""

from __future__ import annotations

from datetime import timedelta
import logging
from typing import Any

from homeassistant.config_entries import ConfigEntry
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import ConfigEntryAuthFailed
from homeassistant.helpers.device_registry import DeviceEntryType, DeviceInfo
from homeassistant.helpers.update_coordinator import CoordinatorEntity, DataUpdateCoordinator, UpdateFailed

from .api import HuskApi, HuskAuthError, HuskError
from .const import DOMAIN, SCAN_SECONDS

_LOGGER = logging.getLogger(__name__)

type HuskEntry = ConfigEntry[HuskCoordinator]


class HuskCoordinator(DataUpdateCoordinator[dict[str, Any]]):
    """Spør som «systemet», og ser derfor bare felles lister."""

    config_entry: HuskEntry

    def __init__(self, hass: HomeAssistant, entry: HuskEntry, api: HuskApi) -> None:
        super().__init__(
            hass,
            _LOGGER,
            name=DOMAIN,
            config_entry=entry,
            update_interval=timedelta(seconds=SCAN_SECONDS),
            always_update=False,
        )
        self.api = api

    async def _async_update_data(self) -> dict[str, Any]:
        try:
            data = await self.api.call("GET", "state")
        except HuskAuthError as err:
            raise ConfigEntryAuthFailed(str(err)) from err
        except HuskError as err:
            raise UpdateFailed(str(err)) from err
        data.pop("now", None)
        return data

    async def act(
        self, method: str, path: str, body: dict[str, Any] | None = None, user_id: str | None = None
    ) -> Any:
        """Endre noe i Husk og hent ny status med en gang."""
        result = await self.api.call(method, path, body, user_id=user_id)
        await self.async_refresh()
        return result


class HuskEntity(CoordinatorEntity[HuskCoordinator]):
    """Felles for alle Husk-entiteter."""

    _attr_has_entity_name = True

    def __init__(self, coordinator: HuskCoordinator, key: str) -> None:
        super().__init__(coordinator)
        entry_id = coordinator.config_entry.entry_id
        self._attr_unique_id = f"{entry_id}_{key}"
        self._attr_device_info = DeviceInfo(
            identifiers={(DOMAIN, entry_id)},
            name="Husk",
            manufacturer="easypeet",
            entry_type=DeviceEntryType.SERVICE,
        )
