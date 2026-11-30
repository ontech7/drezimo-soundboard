import type { ReactNode } from "react";
import type { PressAgain } from "./settings";

// The app's icons: 24×24, drawn with a 2-unit stroke in the text's colour (see .icon in styles.css)

function Icon({ children }: { children: ReactNode }) {
  return (
    <svg className="icon" viewBox="0 0 24 24" aria-hidden="true">
      {children}
    </svg>
  );
}

export const SoundboardIcon = () => (
  <Icon>
    <rect x="3" y="3" width="5" height="5" rx="1" />
    <rect x="9.5" y="3" width="5" height="5" rx="1" />
    <rect x="16" y="3" width="5" height="5" rx="1" />
    <rect x="3" y="9.5" width="5" height="5" rx="1" />
    <rect x="9.5" y="9.5" width="5" height="5" rx="1" />
    <rect x="16" y="9.5" width="5" height="5" rx="1" />
    <rect x="3" y="16" width="5" height="5" rx="1" />
    <rect x="9.5" y="16" width="5" height="5" rx="1" />
    <rect x="16" y="16" width="5" height="5" rx="1" />
  </Icon>
);

/** The user's own sounds, recorded in the app */
export const MicrophoneIcon = () => (
  <Icon>
    <rect x="9" y="3" width="6" height="11" rx="3" />
    <path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21" />
  </Icon>
);

export const BoardIcon = () => (
  <Icon>
    <rect x="5" y="2.5" width="14" height="19" rx="2.5" />
    <rect x="8" y="5.5" width="5" height="3" rx="0.5" />
    <circle cx="15.5" cy="7" r="1.25" />
    <path d="M8.5 13h.01M12 13h.01M15.5 13h.01M8.5 17h.01M12 17h.01M15.5 17h.01" />
  </Icon>
);

export const OverlayIcon = () => (
  <Icon>
    <rect x="2" y="4" width="20" height="14" rx="2" />
    <rect x="12" y="10" width="7" height="5" rx="1" />
    <line x1="8" y1="21" x2="16" y2="21" />
  </Icon>
);

export const SettingsIcon = () => (
  <Icon>
    <line x1="4" y1="7" x2="20" y2="7" />
    <line x1="4" y1="17" x2="20" y2="17" />
    <circle cx="9" cy="7" r="2.5" />
    <circle cx="15" cy="17" r="2.5" />
  </Icon>
);

export const ChevronLeft = () => (
  <Icon>
    <polyline points="15 5 8 12 15 19" />
  </Icon>
);

export const ChevronRight = () => (
  <Icon>
    <polyline points="9 5 16 12 9 19" />
  </Icon>
);

export const SoundIcon = () => (
  <Icon>
    <path d="M9 17V5l11-2v12" />
    <circle cx="6.5" cy="17" r="2.5" />
    <circle cx="17.5" cy="15" r="2.5" />
  </Icon>
);

export const VoiceIcon = () => (
  <Icon>
    <rect x="9" y="3" width="6" height="11" rx="3" />
    <path d="M5.5 11a6.5 6.5 0 0 0 13 0" />
    <line x1="12" y1="17.5" x2="12" y2="21" />
  </Icon>
);

export const DiagnosticsIcon = () => (
  <Icon>
    <rect x="3" y="4" width="18" height="16" rx="2" />
    <polyline points="7 10 10 12.5 7 15" />
    <line x1="12.5" y1="15" x2="16.5" y2="15" />
  </Icon>
);

export const StopIcon = () => (
  <Icon>
    <rect x="6" y="6" width="12" height="12" rx="2" />
  </Icon>
);

/** The sounds muted for this computer only */
export const MuteMeIcon = () => (
  <Icon>
    <path d="M11 5 6.5 9H3.5v6h3l4.5 4z" />
    <line x1="16" y1="9.5" x2="21" y2="14.5" />
    <line x1="21" y1="9.5" x2="16" y2="14.5" />
  </Icon>
);

export const VoiceChangerIcon = () => (
  <Icon>
    <line x1="4" y1="10" x2="4" y2="14" />
    <line x1="8" y1="7" x2="8" y2="17" />
    <line x1="12" y1="4" x2="12" y2="20" />
    <line x1="16" y1="8" x2="16" y2="16" />
    <line x1="20" y1="10.5" x2="20" y2="13.5" />
  </Icon>
);

export const HearMeIcon = () => (
  <Icon>
    <path d="M4 15v-3a8 8 0 0 1 16 0v3" />
    <rect x="3" y="14" width="4.5" height="6.5" rx="1.5" />
    <rect x="16.5" y="14" width="4.5" height="6.5" rx="1.5" />
  </Icon>
);

export const PagesIcon = () => (
  <Icon>
    <path d="M8 3h11a2 2 0 0 1 2 2v11" />
    <rect x="3" y="7" width="14" height="14" rx="2" />
  </Icon>
);

export const MicMuteIcon = () => (
  <Icon>
    <path d="M15 10.5V6a3 3 0 0 0-5.8-1M9 9v2a3 3 0 0 0 5 2.2M5.5 11a6.5 6.5 0 0 0 10.8 4.9M18.5 11a6.4 6.4 0 0 1-.5 2.5" />
    <line x1="12" y1="17.5" x2="12" y2="21" />
    <line x1="4" y1="4" x2="20" y2="20" />
  </Icon>
);

export const ShuffleIcon = () => (
  <Icon>
    <path d="M4 7h3c4.5 0 5.5 10 10 10h3M4 17h3c1.7 0 2.9-1.4 3.9-3.3M13.1 10.3C14.1 8.4 15.3 7 17 7h3" />
    <polyline points="17.5 4.5 20 7 17.5 9.5" />
    <polyline points="17.5 14.5 20 17 17.5 19.5" />
  </Icon>
);

/** Voicemod's background effects */
export const BackgroundIcon = () => (
  <Icon>
    <path d="M3 16c3 0 3-3 6-3s3 3 6 3 3-3 6-3M3 10c3 0 3-3 6-3s3 3 6 3 3-3 6-3" />
  </Icon>
);

export const GoToIcon = () => (
  <Icon>
    <line x1="5" y1="12" x2="19" y2="12" />
    <polyline points="13 6 19 12 13 18" />
  </Icon>
);

export const MacroIcon = () => (
  <Icon>
    <path d="M4 6h9M4 12h6M4 18h9" />
    <path d="M16 9l4 3-4 3z" />
  </Icon>
);

export const PlusIcon = () => (
  <Icon>
    <line x1="12" y1="6" x2="12" y2="18" />
    <line x1="6" y1="12" x2="18" y2="12" />
  </Icon>
);

export const DotsIcon = () => (
  <Icon>
    <path d="M6 12h.01M12 12h.01M18 12h.01" />
  </Icon>
);

export const CloseIcon = () => (
  <Icon>
    <line x1="6" y1="6" x2="18" y2="18" />
    <line x1="18" y1="6" x2="6" y2="18" />
  </Icon>
);

export const SearchIcon = () => (
  <Icon>
    <circle cx="10.5" cy="10.5" r="6.5" />
    <line x1="20" y1="20" x2="15.2" y2="15.2" />
  </Icon>
);

export const CheckIcon = () => (
  <Icon>
    <polyline points="5 12.5 9.5 17 19 7.5" />
  </Icon>
);

export const TrashIcon = () => (
  <Icon>
    <path d="M4 7h16M9 7V4.5h6V7M6.5 7l1 12.5h9l1-12.5" />
  </Icon>
);

export const HelpIcon = () => (
  <Icon>
    <circle cx="12" cy="12" r="9" />
    <path d="M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.6.3-1 .9-1 1.6v.6M12 17h.01" />
  </Icon>
);

export const EditIcon = () => (
  <Icon>
    <path d="M4 20h4L19 9l-4-4L4 16v4zM13 7l4 4" />
  </Icon>
);

export const ResetIcon = () => (
  <Icon>
    <path d="M4 12a8 8 0 1 0 2.4-5.7M4 4v4h4" />
  </Icon>
);

export const ReplayIcon = () => (
  <Icon>
    <path d="M3 12a9 9 0 1 0 2.7-6.4M3 4v5h5" />
    <circle cx="12" cy="12" r="2.5" />
  </Icon>
);

export const UndoIcon = () => (
  <Icon>
    <path d="M9 14L4 9l5-5M4 9h10a6 6 0 0 1 0 12h-3" />
  </Icon>
);

export const RedoIcon = () => (
  <Icon>
    <path d="M15 14l5-5-5-5M20 9H10a6 6 0 0 0 0 12h3" />
  </Icon>
);

export const LockIcon = () => (
  <Icon>
    <path d="M7 11V8a5 5 0 0 1 10 0v3" />
    <rect x="5" y="11" width="14" height="9" rx="1.5" />
  </Icon>
);

export const ChevronUp = () => (
  <Icon>
    <polyline points="7 14 12 9 17 14" />
  </Icon>
);

export const ClockIcon = () => (
  <Icon>
    <circle cx="12" cy="12" r="8.5" />
    <polyline points="12 7.5 12 12 15 14" />
  </Icon>
);

export const PlayIcon = () => (
  <Icon>
    <polygon points="8 5 19 12 8 19" />
  </Icon>
);

export const ChevronDown = () => (
  <Icon>
    <polyline points="7 10 12 15 17 10" />
  </Icon>
);

/** What a pad does when pressed again */
export function PressAgainIcon({ choice }: { choice: PressAgain }) {
  switch (choice) {
    case "voicemod":
      return (
        <Icon>
          <polyline points="3 12 7 12 9 6 12 18 15 9 17 12 21 12" />
        </Icon>
      );
    case "restart":
      return (
        <Icon>
          <path d="M4 12a8 8 0 1 0 2.5-5.8" />
          <polyline points="4 3 4 8 9 8" />
        </Icon>
      );
    case "overlap":
      return (
        <Icon>
          <rect x="3" y="9" width="12" height="12" rx="2" />
          <path d="M9 9V5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-4" />
        </Icon>
      );
    case "stop":
      return <StopIcon />;
    case "pause":
      return (
        <Icon>
          <line x1="9" y1="6" x2="9" y2="18" />
          <line x1="15" y1="6" x2="15" y2="18" />
        </Icon>
      );
    case "hold":
      return (
        <Icon>
          <line x1="12" y1="3" x2="12" y2="12" />
          <polyline points="8.5 8.5 12 12 15.5 8.5" />
          <rect x="5" y="15" width="14" height="5" rx="1.5" />
        </Icon>
      );
  }
}

export const ImportIcon = () => (
  <Icon>
    <path d="M12 4v11" />
    <path d="M7.5 10.5 12 15l4.5-4.5" />
    <path d="M5 17v2h14v-2" />
  </Icon>
);

/** The actions with options of their own (tasks.ts) */
export const ShortcutIcon = () => (
  <Icon>
    <rect x="2" y="6" width="20" height="12" rx="2" />
    <path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M7 14h10" />
  </Icon>
);

export const OpenIcon = () => (
  <Icon>
    <path d="M14 4h6v6M20 4l-9 9" />
    <path d="M18 14v6H4V6h6" />
  </Icon>
);

export const TypeIcon = () => (
  <Icon>
    <path d="M4 7V5h11v2M9.5 5v14M7 19h5M17 11v8M15 11h4M15 19h4" />
  </Icon>
);

export const DiceIcon = () => (
  <Icon>
    <rect x="4" y="4" width="16" height="16" rx="3" />
    <path d="M8.5 8.5h.01M15.5 8.5h.01M12 12h.01M8.5 15.5h.01M15.5 15.5h.01" />
  </Icon>
);

export const RouletteIcon = () => (
  <Icon>
    <circle cx="12" cy="12" r="8.5" />
    <circle cx="12" cy="12" r="3" />
    <path d="M12 3.5V9M12 15v5.5M3.5 12H9M15 12h5.5" />
  </Icon>
);

/** The game room: a gamepad */
export const GamepadIcon = () => (
  <Icon>
    <path d="M7 7.5h10l3.5 3 1 6-2.5 1.5-3-3H8l-3 3-2.5-1.5 1-6z" />
    <path d="M8 9.5V13M6.25 11.25h3.5" />
    <circle cx="16" cy="11.25" r="0.9" />
  </Icon>
);

/** The games: a mole out of its hole, four squares, two cards, a snake */
export const MoleIcon = () => (
  <Icon>
    <path d="M4 20h16M7 20v-6a5 5 0 0 1 10 0v6" />
    <path d="M10 13h.01M14 13h.01" />
  </Icon>
);

export const SimonIcon = () => (
  <Icon>
    <rect x="3.5" y="3.5" width="7" height="7" rx="1.5" />
    <rect x="13.5" y="3.5" width="7" height="7" rx="1.5" />
    <rect x="3.5" y="13.5" width="7" height="7" rx="1.5" />
    <rect x="13.5" y="13.5" width="7" height="7" rx="1.5" />
  </Icon>
);

export const MemoryIcon = () => (
  <Icon>
    <rect x="3" y="5" width="7.5" height="14" rx="1.5" />
    <rect x="13.5" y="5" width="7.5" height="14" rx="1.5" />
    <path d="M6.75 10v4M17.25 10v4" />
  </Icon>
);

export const SnakeIcon = () => (
  <Icon>
    <path d="M4 18h6v-6h6V6h4" />
    <path d="M20 6h.01" />
  </Icon>
);

/** The Wrapped's trophies */
export const TrophyIcon = () => (
  <Icon>
    <path d="M8 21h8M12 17v4M7 4h10v5a5 5 0 0 1-10 0V4z" />
    <path d="M7 6H4.5a2.5 2.5 0 0 0 2.5 4M17 6h2.5a2.5 2.5 0 0 1-2.5 4" />
  </Icon>
);

export const CalendarIcon = () => (
  <Icon>
    <rect x="3.5" y="5" width="17" height="15.5" rx="2" />
    <path d="M3.5 10h17M8 3v4M16 3v4M9 15l2 2 4-4" />
  </Icon>
);

export const MoonIcon = () => (
  <Icon>
    <path d="M20 14.5A8.5 8.5 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z" />
  </Icon>
);

export const BoltIcon = () => (
  <Icon>
    <path d="M13 2.5 4.5 14H11l-1 7.5L18.5 10H12z" />
  </Icon>
);
