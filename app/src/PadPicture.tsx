import { type CSSProperties, type ReactNode, useState } from "react";
import { pictureUrl } from "./boardView";
import { ACTION_COLOURS, type Action, MACRO_COLOUR, type Rgb, rgb } from "./customPages";
import { TASK_COLOURS, type TaskKind } from "./tasks";
import {
  BackgroundIcon,
  DiceIcon,
  GamepadIcon,
  GoToIcon,
  HearMeIcon,
  MacroIcon,
  MicMuteIcon,
  MuteMeIcon,
  OpenIcon,
  OverlayIcon,
  ReplayIcon,
  ResetIcon,
  RouletteIcon,
  ShortcutIcon,
  ShuffleIcon,
  SoundIcon,
  StopIcon,
  TypeIcon,
  VoiceChangerIcon,
  VoiceIcon,
} from "./icons";

const ACTION_ICONS: Record<Action, ReactNode> = {
  stopSounds: <StopIcon />,
  muteMic: <MicMuteIcon />,
  voiceChanger: <VoiceChangerIcon />,
  randomVoice: <ShuffleIcon />,
  hearMyself: <HearMeIcon />,
  muteForMe: <MuteMeIcon />,
  background: <BackgroundIcon />,
  goToPage: <GoToIcon />,
  overlay: <OverlayIcon />,
  resetVolumes: <ResetIcon />,
  saveReplay: <ReplayIcon />,
  gameRoom: <GamepadIcon />,
};

export const TASK_ICONS: Record<TaskKind, ReactNode> = {
  shortcut: <ShortcutIcon />,
  open: <OpenIcon />,
  type: <TypeIcon />,
  randomSound: <DiceIcon />,
  roulette: <RouletteIcon />,
};

interface Props {
  voice?: boolean;
  /** On the pad-image scheme */
  picture?: string | null;
  action?: Action | null;
  macro?: boolean;
  task?: TaskKind | null;
  /** An action's or macro's colour, when not its own */
  tint?: Rgb;
  large?: boolean;
}

/** Voicemod's picture of a sound or voice, over its kind's icon until it loads, or an action's icon in its colour */
export function PadPicture({ voice, picture, action, macro, task, tint, large }: Props) {
  const size = large ? " large" : "";
  if (task) {
    return (
      <span className={`picture action${size}`} style={{ "--tint": rgb(tint ?? TASK_COLOURS[task]) } as CSSProperties}>
        {TASK_ICONS[task]}
      </span>
    );
  }
  if (action || macro) {
    const colour = tint ?? (action ? ACTION_COLOURS[action] : MACRO_COLOUR);
    return (
      <span className={`picture action${size}`} style={{ "--tint": rgb(colour) } as CSSProperties}>
        {action ? ACTION_ICONS[action] : <MacroIcon />}
      </span>
    );
  }
  // Keyed by the picture: the next one never shows the last one's while it loads
  return <Picture key={picture ?? ""} voice={voice} picture={picture} className={`picture${voice ? " voice" : ""}${size}`} />;
}

function Picture({ voice, picture, className }: { voice?: boolean; picture?: string | null; className: string }) {
  const [loaded, setLoaded] = useState(false);
  return (
    <span className={className}>
      {!loaded && (voice ? <VoiceIcon /> : <SoundIcon />)}
      {picture && (
        <img
          src={pictureUrl(picture)}
          alt=""
          loading="lazy"
          draggable={false}
          className={loaded ? "loaded" : undefined}
          onLoad={() => setLoaded(true)}
        />
      )}
    </span>
  );
}
