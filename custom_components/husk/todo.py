"""Én gjøremålsliste per felles liste i Husk."""

from __future__ import annotations

from datetime import date, datetime
from typing import Any, override

from homeassistant.components.todo import TodoItem, TodoItemStatus, TodoListEntity, TodoListEntityFeature
from homeassistant.core import HomeAssistant, callback
from homeassistant.helpers.entity_platform import AddConfigEntryEntitiesCallback
from homeassistant.util import dt as dt_util

from .api import user_of
from .coordinator import HuskCoordinator, HuskEntity, HuskEntry

PARALLEL_UPDATES = 0


async def async_setup_entry(
    hass: HomeAssistant, entry: HuskEntry, async_add_entities: AddConfigEntryEntitiesCallback
) -> None:
    """Lag entiteter, også for lister som kommer til senere."""
    coordinator = entry.runtime_data
    known: set[int] = set()

    @callback
    def sync() -> None:
        lists = {x["id"] for x in coordinator.data["lists"]}
        if new := lists - known:
            async_add_entities(HuskTodoList(coordinator, i) for i in sorted(new))
        known.clear()
        known.update(lists)

    sync()
    entry.async_on_unload(coordinator.async_add_listener(sync))


def parse_due(value: str | None) -> date | datetime | None:
    """Frist fra Husk, i lokal tid."""
    if not value:
        return None
    if len(value) == 10:
        return date.fromisoformat(value)
    return datetime.fromisoformat(value).replace(tzinfo=dt_util.get_default_time_zone())


def format_due(value: date | datetime | None) -> str | None:
    """Frist slik Husk vil ha den."""
    if isinstance(value, datetime):
        return dt_util.as_local(value).strftime("%Y-%m-%dT%H:%M")
    return value.isoformat() if value else None


class HuskTodoList(HuskEntity, TodoListEntity):
    """En felles liste."""

    _attr_supported_features = (
        TodoListEntityFeature.CREATE_TODO_ITEM
        | TodoListEntityFeature.UPDATE_TODO_ITEM
        | TodoListEntityFeature.DELETE_TODO_ITEM
        | TodoListEntityFeature.SET_DUE_DATE_ON_ITEM
        | TodoListEntityFeature.SET_DUE_DATETIME_ON_ITEM
        | TodoListEntityFeature.SET_DESCRIPTION_ON_ITEM
    )
    _attr_icon = "mdi:clipboard-check-outline"

    def __init__(self, coordinator: HuskCoordinator, list_id: int) -> None:
        super().__init__(coordinator, f"list_{list_id}")
        self._list_id = list_id

    @property
    def _list(self) -> dict[str, Any] | None:
        return next((x for x in self.coordinator.data["lists"] if x["id"] == self._list_id), None)

    @property
    @override
    def available(self) -> bool:
        return super().available and self._list is not None

    @property
    @override
    def name(self) -> str | None:
        return self._list["name"] if self._list else None

    def _tasks(self) -> list[dict[str, Any]]:
        data = self.coordinator.data
        return [
            t for t in [*data["tasks"], *data["done"]] if t["list_id"] == self._list_id and t["kind"] == "task"
        ]

    @property
    @override
    def todo_items(self) -> list[TodoItem]:
        return [
            TodoItem(
                uid=str(t["id"]),
                summary=t["title"],
                status=TodoItemStatus.NEEDS_ACTION if t["status"] == "open" else TodoItemStatus.COMPLETED,
                due=parse_due(t["due"]),
                description=t["notes"] or None,
            )
            for t in self._tasks()
        ]

    @override
    async def async_create_todo_item(self, item: TodoItem) -> None:
        await self.coordinator.act(
            "POST",
            "tasks",
            {
                "list_id": self._list_id,
                "title": item.summary,
                "notes": item.description or "",
                "due": format_due(item.due),
            },
            user_of(self._context),
        )

    @override
    async def async_update_todo_item(self, item: TodoItem) -> None:
        old = next((t for t in self._tasks() if str(t["id"]) == item.uid), None)
        path = f"tasks/{int(item.uid or 0)}"
        user = user_of(self._context)
        # Send bare det som er endret, så gjentakelsen ikke forstyrres når noe hukes av.
        changes: dict[str, Any] = {}
        if old is None or item.summary != old["title"]:
            changes["title"] = item.summary
        if old is None or (item.description or "") != old["notes"]:
            changes["notes"] = item.description or ""
        if old is None or format_due(item.due) != old["due"]:
            changes["due"] = due = format_due(item.due)
            if old and old["start"] and (due is None or old["start"] > due[:10]):
                changes["start"] = None
        if changes:
            await self.coordinator.act("PATCH", path, changes, user)
        was_open = old is None or old["status"] == "open"
        if item.status == TodoItemStatus.COMPLETED and was_open:
            await self.coordinator.act("POST", f"{path}/done", {}, user)
        elif item.status == TodoItemStatus.NEEDS_ACTION and not was_open:
            await self.coordinator.act("POST", f"{path}/undo", {}, user)

    @override
    async def async_delete_todo_items(self, uids: list[str]) -> None:
        for uid in uids:
            await self.coordinator.act("DELETE", f"tasks/{int(uid)}", None, user_of(self._context))
