import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { type CSSProperties, type ReactNode, useEffect, useRef, useState } from "react";
import { isLit, type Led, ledColor, pressKey, pressPad } from "../boardView";
import { Row, Section, Toggle } from "../controls";
import { useDisplayFrame } from "../display";
import { DisplayCanvas, useCrispSize } from "../DisplayPreview";
import { useTexts } from "../i18n";
import { BoltIcon, MemoryIcon, MoleIcon, SimonIcon, SnakeIcon } from "../icons";
import { type SettingsView, saveSettings } from "../settings";

export type GameId = "moles" | "simon" | "memory" | "reflex" | "snake";

/** In the board's order (src-tauri/src/controller/games.rs) */
export const GAMES: { id: GameId; icon: ReactNode; colour: [number, number, number] }[] = [
  { id: "moles", icon: <MoleIcon />, colour: [34, 224, 90] },
  { id: "simon", icon: <SimonIcon />, colour: [255, 60, 50] },
  { id: "memory", icon: <MemoryIcon />, colour: [150, 70, 255] },
  { id: "reflex", icon: <BoltIcon />, colour: [36, 200, 224] },
  { id: "snake", icon: <SnakeIcon />, colour: [255, 176, 32] },
];

const STOP = 2;

/** The room as the board has it (RoomView in src-tauri/src/controller/games.rs) */
interface RoomView {
  selected: GameId;
  playing: boolean;
  ended: boolean;
  pads: Led[];
  keys: Led[];
}

/** A game played at least once; no best while no result was worth a record (src-tauri/src/wrapped.rs) */
interface GameRecord {
  id: GameId;
  best: number | null;
  /** As `YYYY-MM-DD` */
  day: string | null;
  played: number;
}

function useGameRoom(): RoomView | null {
  const [room, setRoom] = useState<RoomView | null>(null);
  useEffect(() => {
    let updated = false;
    const unlisten = listen<RoomView | null>("game-room", (event) => {
      updated = true;
      setRoom(event.payload);
    });
    invoke<RoomView | null>("game_room")
      .then((current) => {
        if (!updated) setRoom(current);
      })
      .catch((error) => console.error("cannot read the game room", error));
    return () => {
      unlisten.then((stop) => stop());
    };
  }, []);
  return room;
}

function useGameRecords(): Map<GameId, GameRecord> {
  const [records, setRecords] = useState<GameRecord[]>([]);
  useEffect(() => {
    const refresh = () => {
      invoke<GameRecord[]>("game_records")
        .then(setRecords)
        .catch((error) => console.error("cannot read the games' records", error));
    };
    refresh();
    // A game just counted, or the counts of a backup
    const stops = [listen("game-recorded", refresh), listen("stats-replaced", refresh)];
    return () => {
      stops.forEach((stop) => stop.then((unlisten) => unlisten()));
    };
  }, []);
  return new Map(records.map((record) => [record.id, record]));
}

function openRoom(game: GameId | null) {
  invoke("open_game_room", { game }).catch((error) => console.error("cannot open the game room", error));
}

function closeRoom() {
  invoke("close_game_room").catch((error) => console.error("cannot close the game room", error));
}

export function GamesPage({ settings }: { settings: SettingsView }) {
  const texts = useTexts();
  const words = texts.games;
  const room = useGameRoom();
  const records = useGameRecords();
  const day = (value: string) => {
    const [year, month, date] = value.split("-").map(Number);
    return new Intl.DateTimeFormat(words.locale, { day: "numeric", month: "short", year: "numeric" }).format(
      new Date(year, month - 1, date)
    );
  };

  return (
    <>
      <p className="muted page-intro">{words.intro}</p>
      {room && <LiveRoom room={room} />}
      <div className="game-cards">
        {GAMES.map(({ id, icon, colour }) => {
          const record = records.get(id);
          const playing = room?.playing && room.selected === id;
          return (
            <article
              key={id}
              className={playing ? "game-card playing" : "game-card"}
              style={{ "--game": `rgb(${colour.join(", ")})` } as CSSProperties}
            >
              <header>
                <span className="game-tile">{icon}</span>
                <h2>{words.names[id]}</h2>
                {playing && <span className="game-chip">{words.playing}</span>}
              </header>
              <p className="muted">{words.rules[id]}</p>
              <footer>
                <div className="game-record">
                  <span>{words.record}</span>
                  {record?.best != null && record.day ? (
                    <>
                      <b>{words.value[id](record.best)}</b>
                      <span>
                        {day(record.day)} · {words.played(record.played)}
                      </span>
                    </>
                  ) : record ? (
                    <>
                      <b className="muted">{words.noResult}</b>
                      <span>{words.played(record.played)}</span>
                    </>
                  ) : (
                    <b className="muted">{words.noRecord}</b>
                  )}
                </div>
                {playing ? (
                  <button type="button" className="button secondary" onClick={() => pressKey(STOP)}>
                    {words.stop}
                  </button>
                ) : (
                  <button type="button" className="button" onClick={() => openRoom(id)}>
                    {words.play}
                  </button>
                )}
              </footer>
            </article>
          );
        })}
      </div>
      <Section>
        <Row label={words.sounds} text={words.soundsText}>
          <Toggle
            label={words.sounds}
            checked={settings.gameSounds}
            onChange={(gameSounds) => saveSettings({ ...settings, gameSounds })}
          />
        </Row>
        <Row label={words.fromBoard} text={words.fromBoardText}>
          <button type="button" className="button secondary" disabled={!!room} onClick={() => openRoom(null)}>
            {words.openRoom}
          </button>
        </Row>
      </Section>
    </>
  );
}

/** The board while the room has it, played with the mouse too */
function LiveRoom({ room }: { room: RoomView }) {
  const words = useTexts().games;
  const frame = useDisplayFrame();
  const size = useCrispSize(2);
  const name = words.names[room.selected];
  const line = room.playing ? words.live.playing : room.ended ? words.live.ended : words.live.menu;
  return (
    <section className="card game-live">
      <header>
        <div>
          <h2>{room.playing || room.ended ? name : words.room}</h2>
          <p className="muted">{line}</p>
        </div>
        {room.playing ? (
          <button type="button" className="button secondary" onClick={() => pressKey(STOP)}>
            {words.stop}
          </button>
        ) : (
          <button type="button" className="button secondary" onClick={closeRoom}>
            {words.leave}
          </button>
        )}
      </header>
      <div className="game-live-body">
        <div className="pads game-board">
          {room.pads.map((led, index) => (
            <GamePad key={index} index={index} led={led} />
          ))}
        </div>
        {frame && (
          <div className="game-screen">
            <DisplayCanvas frame={frame} className="display-small" style={size} />
          </div>
        )}
      </div>
      <p className="muted game-hint">{words.live.hint}</p>
    </section>
  );
}

function GamePad({ index, led }: { index: number; led: Led }) {
  const pressed = useRef(false);
  const press = (down: boolean) => {
    if (pressed.current === down) return;
    pressed.current = down;
    pressPad(index, down);
  };
  useEffect(() => () => press(false), []);
  return (
    <button
      type="button"
      tabIndex={-1}
      aria-hidden="true"
      className={["pad", led.effect, isLit(led) ? "lit" : ""].join(" ")}
      style={{ "--led": ledColor(led) } as CSSProperties}
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        press(true);
      }}
      onPointerUp={() => press(false)}
      onPointerCancel={() => press(false)}
      onLostPointerCapture={() => press(false)}
    />
  );
}
