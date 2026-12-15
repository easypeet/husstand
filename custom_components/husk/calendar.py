"""Alt med frist, som kalender."""

from __future__ import annotations

from datetime import date, datetime, timedelta
from typing import Any, override

from homeassistant.components.calendar import CalendarEntity, CalendarEvent
from homeassistant.core import HomeAssistant
from homeassistant.helpers.entity_platform import AddConfigEntryEntitiesCallback
from homeassistant.util import dt as dt_util

from .coordinator import HuskCoordinator, HuskEntity, HuskEntry

PARALLEL_UPDATES = 0


async def async_setup_entry(
    hass: HomeAssistant, entry: HuskEntry, async_add_entities: AddConfigEntryEntitiesCallback
) -> None:
    """Sett opp kalenderen."""
    async_add_entities([HuskCalendar(entry.runtime_data)])


def to_event(x: dict[str, Any]) -> CalendarEvent:
    """Gjør om en forekomst fra Husk."""
    start, end = date.fromisoformat(x["start"]), date.fromisoformat(x["end"])
    common = {"summary": x["title"], "description": x["notes"] or x["list"], "uid": str(x["id"])}
    if x["time"]:
        at = datetime.fromisoformat(f"{x['end']}T{x['time']}").replace(tzinfo=dt_util.get_default_time_zone())
        return CalendarEvent(start=at, end=at + timedelta(hours=1), **common)
    return CalendarEvent(start=start, end=end + timedelta(days=1), **common)


class HuskCalendar(HuskEntity, CalendarEntity):
    """Felles oppgaver og avtaler."""

    _attr_icon = "mdi:calendar-check"
    _attr_translation_key = "calendar"

    def __init__(self, coordinator: HuskCoordinator) -> None:
        super().__init__(coordinator, "calendar")

    @property
    @override
    def event(self) -> CalendarEvent | None:
        today = self.coordinator.data["today"]
        for t in self.coordinator.data["tasks"]:
            if t["due"] and t["due"][:10] >= today:
                day = t["due"][:10]
                return to_event(
                    {
                        "id": t["id"],
                        "title": t["title"],
                        "notes": t["notes"],
                        "list": t["list"],
                        "start": t["start"] or day,
                        "end": day,
                        "time": t["due"][11:16] or None,
                    }
                )
        return None

    @override
    async def async_get_events(
        self, hass: HomeAssistant, start_date: datetime, end_date: datetime
    ) -> list[CalendarEvent]:
        first = dt_util.as_local(start_date).date()
        last = dt_util.as_local(end_date).date() + timedelta(days=1)
        rows = await self.coordinator.api.call(
            "GET", "calendar", params={"from": first.isoformat(), "to": last.isoformat()}
        )
        events = [to_event(x) for x in rows]
        return [e for e in events if e.end_datetime_local > start_date and e.start_datetime_local < end_date]
