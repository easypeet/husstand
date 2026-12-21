from datetime import date, datetime, timedelta

import pytest

from homeassistant.components import conversation
from homeassistant.config_entries import SOURCE_HASSIO, SOURCE_USER
from homeassistant.core import Context
from homeassistant.helpers.service_info.hassio import HassioServiceInfo
from homeassistant.setup import async_setup_component
from homeassistant.util import dt as dt_util

from .conftest import TOKEN

LIST = "todo.husk_felles"


async def items(hass, entity=LIST):
    r = await hass.services.async_call(
        "todo", "get_items", {"entity_id": entity, "status": ["needs_action", "completed"]}, blocking=True, return_response=True
    )
    return r[entity]["items"]


async def say(hass, text, context=None):
    r = await conversation.async_converse(hass, text, None, context or Context(), language="nb", agent_id="conversation.home_assistant")
    return r.response.speech["plain"]["speech"], r.response.response_type.value


async def test_todo_rundtur(hass, entry):
    assert hass.states.get(LIST).state == "0"
    assert hass.states.get("todo.husk_hage")
    # Private lister skal ikke bli entiteter
    assert len(hass.states.async_entity_ids("todo")) == 2
    await hass.services.async_call(
        "todo", "add_item", {"entity_id": LIST, "item": "Kjøpe melk", "due_date": "2030-01-02", "description": "lett"}, blocking=True
    )
    (i,) = await items(hass)
    assert (i["summary"], i["due"], i["description"], i["status"]) == ("Kjøpe melk", "2030-01-02", "lett", "needs_action")
    await hass.services.async_call("todo", "update_item", {"entity_id": LIST, "item": i["uid"], "due_datetime": "2030-01-02 14:30:00"}, blocking=True)
    (i,) = await items(hass)
    assert datetime.fromisoformat(i["due"]).replace(tzinfo=None) == datetime(2030, 1, 2, 14, 30)
    await hass.services.async_call("todo", "update_item", {"entity_id": LIST, "item": "Kjøpe melk", "status": "completed"}, blocking=True)
    assert (await items(hass))[0]["status"] == "completed"
    await hass.services.async_call("todo", "update_item", {"entity_id": LIST, "item": i["uid"], "status": "needs_action"}, blocking=True)
    assert (await items(hass))[0]["status"] == "needs_action"
    await hass.services.async_call("todo", "remove_item", {"entity_id": LIST, "item": i["uid"]}, blocking=True)
    assert not await items(hass)


async def test_gjentakelse_kommer_tilbake(hass, entry):
    await hass.services.async_call("husk", "add", {"text": "vanne plantene hver uke"}, blocking=True)
    (i,) = await items(hass)
    today = dt_util.now().date()
    assert i["due"] == today.isoformat()
    assert hass.states.get("sensor.husk_i_dag").state == "1"
    await hass.services.async_call("todo", "update_item", {"entity_id": LIST, "item": i["uid"], "status": "completed"}, blocking=True)
    (i,) = await items(hass)
    assert (i["status"], i["due"]) == ("needs_action", (today + timedelta(days=7)).isoformat())


async def test_forfalt_sensor_og_varselknapp(hass, entry):
    y = (dt_util.now().date() - timedelta(days=2)).isoformat()
    await hass.services.async_call("todo", "add_item", {"entity_id": LIST, "item": "Ta ut søpla", "due_date": y}, blocking=True)
    s = hass.states.get("sensor.husk_forfalt")
    assert s.state == "1"
    t = s.attributes["oppgaver"][0]
    assert (t["tittel"], t["dager_over"]) == ("Ta ut søpla", 2)
    hass.bus.async_fire("mobile_app_notification_action", {"action": f"HUSK_DONE_{t['id']}"})
    hass.bus.async_fire("mobile_app_notification_action", {"action": "HUSK_DONE_x"})
    await hass.async_block_till_done(wait_background_tasks=True)
    assert hass.states.get("sensor.husk_forfalt").state == "0"


async def test_tale(hass, entry, hass_admin_user):
    hass_admin_user.name = "Petter Ødegård"
    ctx = Context(user_id=hass_admin_user.id)
    assert await say(hass, "legg til tannlegen 3. mars klokka 14", ctx) == ("Lagt til Tannlegen, 3. mars klokka 14:00.", "action_done")
    for text, start in [
        ("husk å vanne plantene 7 dager etter forrige vanning", "Lagt til Vanne plantene, "),
        ("minn meg på å kjøpe gave i morgen", "Lagt til Kjøpe gave, i morgen."),
        ("jeg har vannet plantene", "Fint, Vanne plantene er gjort. Neste gang er"),
        ("marker kjøpe gave som gjort", "Fint, Kjøpe gave er gjort."),
        ("jeg har spist middag", "Jeg fant ingen oppgave"),
        ("hva må vi gjøre i dag", "Ingenting står på planen i dag."),
        ("hva må vi gjøre denne uka", "Ingenting står på planen i dag."),
        ("hva har vi glemt", "Ingenting er over fristen"),
    ]:
        got = await say(hass, text, ctx)
        assert got[0].startswith(start), (text, got)
    h = await entry.runtime_data.api.call("GET", "history")
    assert {x["user"] for x in h} == {"Petter Ødegård"}


async def test_tale_odelegger_ikke_det_vanlige(hass, entry):
    hass.states.async_set("light.stue", "off", {"friendly_name": "Stue lys"})
    calls = []
    hass.services.async_register("light", "turn_on", lambda c: calls.append(c))
    speech, kind = await say(hass, "slå på stue lys")
    assert kind == "action_done" and calls, speech
    hass.states.async_set("todo.shopping_list", "0")
    added = []

    async def add(call):
        added.append(call.data)

    hass.services.async_register("todo", "add_item", add)
    assert (await say(hass, "legg til melk på handlelista"))[0] == "Melk er lagt på handlelista."
    assert added[0]["item"] == "Melk"
    assert not await items(hass)


async def test_sprakmodell_ser_verktoyene(hass, entry):
    from homeassistant.helpers import intent

    h = {x.intent_type: x for x in intent.async_get(hass)}
    assert {"HuskAdd", "HuskDone", "HuskAgenda"} <= set(h)
    r = await intent.async_handle(hass, "test", "HuskAgenda", {"period": {"value": "uke"}}, context=Context())
    assert "Ingenting" in r.speech["plain"]["speech"]


async def test_kalender(hass, entry):
    await hass.services.async_call("husk", "add", {"text": "male huset i juni 2030"}, blocking=True)
    await hass.services.async_call("husk", "add", {"text": "tannlegen 3.3.2030 kl 14"}, blocking=True)
    r = await hass.services.async_call(
        "calendar", "get_events",
        {"entity_id": "calendar.husk_kalender", "start_date_time": "2030-01-01 00:00:00", "end_date_time": "2030-12-31 00:00:00"},
        blocking=True, return_response=True,
    )
    a, b = r["calendar.husk_kalender"]["events"]
    assert (a["summary"], a["start"][:16]) == ("Tannlegen", "2030-03-03T14:00")
    assert (b["start"], b["end"]) == ("2030-06-01", "2030-07-01")


async def test_kort_over_websocket(hass, entry, hass_ws_client, hass_admin_user):
    ws = await hass_ws_client(hass)

    async def call(**m):
        await ws.send_json_auto_id(m)
        while True:
            r = await ws.receive_json()
            if r["type"] == "result":
                return r

    assert (await call(type="husk/subscribe"))["success"]
    r = await call(type="husk/quick", text="rydde boden i dag")
    tid = r["result"]["task"]["id"]
    s = (await call(type="husk/state"))["result"]
    assert [t["title"] for t in s["tasks"]] == ["Rydde boden"]
    assert any(not x["shared"] for x in s["lists"])  # egen privat liste
    r = await call(type="husk/act", task_id=tid, action="done", due=s["tasks"][0]["due"], by=s["me"])
    assert r["result"]["status"] == "done"
    assert (await call(type="husk/act", task_id=tid, action="undo"))["result"]["status"] == "open"
    r = await call(type="husk/act", task_id=999, action="done")
    assert r["error"]["message"] == "Fant ikke oppgaven"


async def test_oppsett(hass, husk):
    assert await async_setup_component(hass, "homeassistant", {})
    flow = hass.config_entries.flow
    r = await flow.async_init("husk", context={"source": SOURCE_USER})
    r = await flow.async_configure(r["flow_id"], {"url": husk, "token": "feil"})
    assert r["errors"] == {"base": "invalid_auth"}
    r = await flow.async_configure(r["flow_id"], {"url": "http://127.0.0.1:1", "token": TOKEN})
    assert r["errors"] == {"base": "cannot_connect"}
    flow.async_abort(r["flow_id"])
    host, port = husk.removeprefix("http://").split(":")
    info = HassioServiceInfo(config={"host": host, "port": int(port), "token": TOKEN}, name="Husk", slug="husk", uuid="abc")
    r = await flow.async_init("husk", context={"source": SOURCE_HASSIO}, data=info)
    assert r["step_id"] == "confirm"


@pytest.mark.parametrize("headers", [{}, {"Authorization": "Bearer x"}, {"X-Remote-User-Id": "a"}])
async def test_ingen_adgang_uten_token(husk, headers):
    import aiohttp

    async with aiohttp.ClientSession() as c:
        for p in ("/", "/api/state", "/api/history"):
            async with c.get(husk + p, headers=headers) as r:
                assert r.status == 401


async def test_egen_agent_trenger_ingen_innledning(hass, entry, hass_admin_user):
    ctx = Context(user_id=hass_admin_user.id)

    async def ask(text):
        r = await conversation.async_converse(hass, text, None, ctx, language="nb", agent_id="conversation.husk")
        return r.response.speech["plain"]["speech"]

    assert await ask("tannlegen tredje mars klokka fjorten") == "Lagt til Tannlegen, 3. mars klokka 14:00."
    assert (await ask("husk å vanne plantene i dag")).startswith("Lagt til Vanne plantene")
    assert (await ask("Legg til rydde boden i morgen")).startswith("Lagt til Rydde boden")
    assert [i["summary"] for i in await items(hass)] == ["Vanne plantene", "Rydde boden"]  # avtaler er ikke gjøremål
    assert (await ask("jeg har vannet plantene")).startswith("Fint, Vanne plantene er gjort")
    assert (await ask("rydde boden er gjort")).startswith("Fint, Rydde boden er gjort")
    assert "Tannlegen" not in await ask("hva må vi gjøre i dag")
    assert (await ask("hva har vi glemt")).startswith("Ingenting er over fristen")
    hass.states.async_set("todo.shopping_list", "0")
    added = []

    async def add(call):
        added.append(call.data)

    hass.services.async_register("todo", "add_item", add)
    assert await ask("melk på handlelista") == "Melk er lagt på handlelista."
    assert added[0]["item"] == "Melk"


async def test_alle_i_husstanden_kan_velges(hass, hass_admin_user, hass_read_only_user, entry):
    hass_admin_user.name = "Petter"
    hass_read_only_user.name = "Julie"
    await hass.config_entries.async_reload(entry.entry_id)
    await hass.async_block_till_done()
    s = await entry.runtime_data.api.call("GET", "state")
    assert {"Petter", "Julie"} <= {u["name"] for u in s["users"]}


async def test_endre_og_slette_fra_kortet(hass, entry, hass_ws_client, hass_admin_user):
    ws = await hass_ws_client(hass)

    async def call(**m):
        await ws.send_json_auto_id(m)
        while True:
            r = await ws.receive_json()
            if r["type"] == "result":
                return r

    tid = (await call(type="husk/quick", text="rydde boden i dag"))["result"]["task"]["id"]
    s = (await call(type="husk/state"))["result"]
    mine = next(x["id"] for x in s["lists"] if not x["shared"])
    r = await call(type="husk/update", task_id=tid, title="Rydde garasjen", due="2027-01-20T18:30", start="2027-01-10", notes="Ta med henger", list_id=mine)
    assert r["success"], r
    t = r["result"]
    assert (t["title"], t["due"], t["start"], t["notes"], t["list_id"]) == ("Rydde garasjen", "2027-01-20T18:30", "2027-01-10", "Ta med henger", mine)
    r = await call(type="husk/update", task_id=tid, start="2027-02-01")
    assert not r["success"]
    assert (await call(type="husk/update", task_id=tid, due="i morgen"))["error"]["code"] == "invalid_format"
    assert (await call(type="husk/delete", task_id=tid))["result"] == {"ok": True}
    assert (await call(type="husk/state"))["result"]["tasks"] == []
    assert (await call(type="husk/delete", task_id=tid))["error"]["message"] == "Fant ikke oppgaven"


async def test_sprakmodell_hjelper_naar_det_er_uklart(hass, entry, hass_admin_user, monkeypatch):
    from homeassistant.components import ai_task

    from custom_components.husk import smart

    asked = []

    class Result:
        data = {"title": "rydde garasjen", "date": "2027-01-31", "start": "2027-01-24", "time": "", "repeat": "", "after_done": False, "list": "", "kind": "task"}

    async def generate(hass, **kw):
        asked.append(kw)
        return Result()

    monkeypatch.setattr(smart, "entity", lambda hass: "ai_task.cloud")
    monkeypatch.setattr(ai_task, "async_generate_data", generate)
    ctx = Context(user_id=hass_admin_user.id)

    async def ask(text):
        r = await conversation.async_converse(hass, text, None, ctx, language="nb", agent_id="conversation.husk")
        return r.response.speech["plain"]["speech"]

    # Forstått uten hjelp: ingen spørsmål til språkmodellen.
    assert (await ask("legg til tømme postkassen i morgen")).startswith("Lagt til Tømme postkassen")
    assert asked == []
    # Uklart: språkmodellen tolker, og svaret brukes.
    assert (await ask("rydde garasjen siste uka i januar")).startswith("Lagt til Rydde garasjen")
    assert "siste uka i januar" in asked[0]["instructions"]
    t = next(i for i in await items(hass) if i["summary"] == "Rydde garasjen")
    assert t["due"] == "2027-01-31"
    # Svarer den ikke, brukes den vanlige tolkingen.

    async def broken(hass, **kw):
        raise TimeoutError

    monkeypatch.setattr(ai_task, "async_generate_data", broken)
    assert (await ask("male gjerdet tre uker før påske")).startswith("Lagt til")
    # Kan slås av.
    hass.config_entries.async_update_entry(entry, options={"pause": 1.5, "smart": False})
    await hass.async_block_till_done()
    asked.clear()
    monkeypatch.setattr(ai_task, "async_generate_data", generate)
    await ask("vaske bilen siste uka i mars")
    assert asked == []


async def test_lengre_pause_for_tale(hass, entry):
    from homeassistant.components.assist_pipeline import default_pipeline as dp, vad

    seg = dp.VoiceCommandSegmenter(silence_seconds=0.7)
    assert seg.silence_seconds == 1.5
    assert seg._silence_seconds_left == 1.5
    r = await hass.config_entries.options.async_init(entry.entry_id)
    r = await hass.config_entries.options.async_configure(r["flow_id"], {"pause": 2.2, "smart": True})
    await hass.async_block_till_done()
    assert dp.VoiceCommandSegmenter(silence_seconds=0.7).silence_seconds == 2.2
    await hass.config_entries.async_unload(entry.entry_id)
    assert dp.VoiceCommandSegmenter is vad.VoiceCommandSegmenter


async def test_lagt_paa_julies_liste(hass, hass_admin_user, hass_read_only_user, entry):
    hass_admin_user.name = "Petter"
    hass_read_only_user.name = "Julie"
    await hass.config_entries.async_reload(entry.entry_id)
    await hass.async_block_till_done()
    r = await conversation.async_converse(
        hass, "legg til fylle bsu konto i januar i Julie sin liste", None, Context(user_id=hass_admin_user.id), language="nb", agent_id="conversation.husk"
    )
    assert r.response.speech["plain"]["speech"].endswith("på lista til Julie.")
    julie = await entry.runtime_data.api.call("GET", "state", user_id=hass_read_only_user.id)
    assert [t["title"] for t in julie["tasks"]] == ["Fylle bsu konto"]
    petter = await entry.runtime_data.api.call("GET", "state", user_id=hass_admin_user.id)
    assert petter["tasks"] == []
