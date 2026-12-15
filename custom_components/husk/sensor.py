"""Antall oppgaver som er over fristen, og antall i dag."""

from __future__ import annotations

from typing import Any, override

from homeassistant.components.sensor import SensorEntity, SensorStateClass
from homeassistant.core import HomeAssistant
from homeassistant.helpers.entity_platform import AddConfigEntryEntitiesCallback

from .coordinator import HuskCoordinator, HuskEntity, HuskEntry

PARALLEL_UPDATES = 0


async def async_setup_entry(
    hass: HomeAssistant, entry: HuskEntry, async_add_entities: AddConfigEntryEntitiesCallback
) -> None:
    """Sett opp sensorene."""
    c = entry.runtime_data
    async_add_entities(
        [
            HuskCount(c, "overdue", "forfalt", "mdi:alert-circle-check-outline"),
            HuskCount(c, "today", "idag", "mdi:calendar-today"),
        ]
    )


class HuskCount(HuskEntity, SensorEntity):
    """Teller oppgaver i en gruppe."""

    _attr_state_class = SensorStateClass.MEASUREMENT
    _attr_native_unit_of_measurement = "oppgaver"
    _unrecorded_attributes = frozenset({"oppgaver"})

    def __init__(self, coordinator: HuskCoordinator, key: str, bucket: str, icon: str) -> None:
        super().__init__(coordinator, key)
        self._attr_translation_key = key
        self._attr_icon = icon
        self._bucket = bucket

    def _tasks(self) -> list[dict[str, Any]]:
        return [t for t in self.coordinator.data["tasks"] if t["bucket"] == self._bucket]

    @property
    @override
    def native_value(self) -> int:
        return len(self._tasks())

    @property
    @override
    def extra_state_attributes(self) -> dict[str, Any]:
        return {
            "oppgaver": [
                {"id": t["id"], "tittel": t["title"], "liste": t["list"], "frist": t["due"], "dager_over": t["days_late"]}
                for t in self._tasks()[:50]
            ]
        }
