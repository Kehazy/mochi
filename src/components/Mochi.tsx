/**
 * Accessoires qui distinguent les agents de l'équipe : volumes doux et sans contour, comme la mascotte.
 * `face` se place derrière les yeux et suit le regard ; `worn` est posé sur le corps.
 */
const accessories: Record<string, { face?: React.ReactNode; worn?: React.ReactNode }> = {
  crown: {
    worn: (
      <g transform="translate(0 3) rotate(-7 50 12)">
        <path d="M27 17q23 7 46 0v3q-23 7-46 0Z" fill="#2b1517" opacity=".16" />
        <path d="M28 16 24-4q0-4 3-2l11 8L48-9q2-2 4 0L62 2l11-8q3-2 3 2l-4 20q-22 6-44 0Z" fill="#f6c445" />
        <path d="M26.7 9q23.3 6 46.6 0L72 16q-22 6-44 0Z" fill="#dc9a2c" />
        <g fill="#ffe08a">
          <circle cx="25" cy="-6" r="4" />
          <circle cx="50" cy="-11" r="4.5" />
          <circle cx="75" cy="-6" r="4" />
        </g>
        <circle cx="50" cy="7" r="4.5" fill="#e8576f" />
        <circle cx="48.5" cy="5.5" r="1.4" fill="#fff" opacity=".8" />
      </g>
    ),
  },
  glasses: {
    face: (
      <g strokeLinecap="round">
        <path d="M20 46 9 43m71 3 11-3" stroke="#2f3f66" strokeWidth="4" />
        <g fill="#fff" fillOpacity=".5" stroke="#2f3f66" strokeWidth="4.5">
          <circle cx="34" cy="48.5" r="13.5" />
          <circle cx="66" cy="48.5" r="13.5" />
        </g>
        <path d="M47.5 47q2.5-3 5 0" fill="none" stroke="#2f3f66" strokeWidth="4.5" />
        <path d="M25.5 47q1-5 5-7m27 7q1-5 5-7" fill="none" stroke="#fff" strokeWidth="2.5" />
      </g>
    ),
  },
  headset: {
    worn: (
      <g fill="none" strokeLinecap="round">
        <path d="M6 46C8 24 25 7 50 7s42 17 44 39" stroke="#6f7f9a" strokeWidth="8" />
        <path d="M17 24C25 13 36 7 50 7" stroke="#a9b6cb" strokeWidth="3" />
        <path d="M92 62q-3 14-19 14" stroke="#6f7f9a" strokeWidth="4" />
        <rect x="62" y="71.5" width="14" height="9" rx="4.5" fill="#f0764c" />
        <rect x="7" y="39" width="10" height="26" rx="5" fill="#46536a" />
        <rect x="83" y="39" width="10" height="26" rx="5" fill="#46536a" />
        <rect x="-2" y="36" width="13" height="32" rx="6.5" fill="#f0764c" />
        <rect x="89" y="36" width="13" height="32" rx="6.5" fill="#f0764c" />
        <path d="M2.5 44v9m91-9v9" stroke="#ffb491" strokeWidth="3" />
      </g>
    ),
  },
  beret: {
    worn: (
      <g transform="rotate(-9 50 14)">
        <path d="M22 22q28 9 56 0v4q-28 8-56 0Z" fill="#2b1517" opacity=".16" />
        <path d="M54-7q-1-3 3-5" fill="none" stroke="#9c2f55" strokeWidth="5" strokeLinecap="round" />
        <path d="M21 21C6 17 8-7 50-8s50 21 29 29q-29 7-58 0Z" fill="#cf4a74" />
        <path d="M21 16q29 8 58 0 2 4-1 7-28 8-56 0-3-3-1-7Z" fill="#9c2f55" />
        <path d="M23 5q6-6 17-7" fill="none" stroke="#f08fac" strokeWidth="4.5" strokeLinecap="round" />
      </g>
    ),
  },
  magnifier: {
    face: (
      <g strokeLinecap="round">
        <path d="m78 63 13 15" stroke="#7a4a2b" strokeWidth="9" />
        <path d="m77 61.5 3.5 4" stroke="#e9eef5" strokeWidth="7" />
        <circle cx="65" cy="48.5" r="18" fill="#dff3ff" stroke="#46536a" strokeWidth="5" />
        <path d="M53 47q1-7 7-10" fill="none" stroke="#fff" strokeWidth="3.5" />
      </g>
    ),
  },
  tie: {
    worn: (
      <g transform="translate(-9 -11.5) scale(1.18)" strokeLinejoin="round">
        <path d="m46 72-5 13q4 4 9 6 5-2 9-6l-5-13Z" fill="#3565b0" />
        <path d="m43.5 79 13 6-1.5 4.5L42 83.5Z" fill="#8fb6ee" />
        <path d="M50 70 31 63q-3 9 5 17Zm0 0 19-7q3 9-5 17Z" fill="#fff" stroke="#fff" strokeWidth="2" />
        <path d="M43 67.5q7-3 14 0l-2.5 8q-4.5 2-9 0Z" fill="#264c8a" />
      </g>
    ),
  },
  shield: {
    worn: (
      <g strokeLinejoin="round">
        <path d="M50 61q8 5 16 4 2 20-16 28-18-8-16-28 8 1 16-4Z" fill="#fff" stroke="#fff" strokeWidth="5" />
        <path d="M50 61q8 5 16 4 2 20-16 28-18-8-16-28 8 1 16-4Z" fill="#4c7fe0" />
        <path d="M50 61q8 5 16 4 2 20-16 28Z" fill="#3563bd" />
        <path d="m43 76 5 5.5 9.5-10" fill="none" stroke="#fff" strokeWidth="4.5" strokeLinecap="round" />
      </g>
    ),
  },
  antenna: {
    worn: (
      <g>
        <path d="M41 13Q40 2 32-4m27 17Q60 2 68-4" fill="none" stroke="#7c8ca6" strokeWidth="4.5" strokeLinecap="round" />
        <circle cx="31" cy="-5" r="6.5" fill="#f0764c" />
        <circle cx="69" cy="-5" r="6.5" fill="#f0764c" />
        <circle cx="29" cy="-7" r="2" fill="#fff" opacity=".75" />
        <circle cx="67" cy="-7" r="2" fill="#fff" opacity=".75" />
      </g>
    ),
  },
  leaf: {
    worn: (
      <g strokeLinecap="round">
        <path d="M50 13q1-7-1-12" fill="none" stroke="#3f8a4d" strokeWidth="4.5" />
        <path d="M49 3C34 5 26-3 24-13c14-2 25 4 25 16Z" fill="#5fb567" />
        <path d="M49 3c-1-14 11-21 28-19C76-2 65 6 49 3Z" fill="#86d07c" />
        <path d="M55-1q6-7 13-9M43-2q-5-4-10-6" fill="none" stroke="#3f8a4d" strokeWidth="2.2" opacity=".6" />
      </g>
    ),
  },
};

export type Mood = "idle" | "thinking" | "working" | "waiting" | "failed";

/** Mascotte et indicateur d'activité : sa forme suit l'état de l'agent. */
interface Props {
  mood?: Mood;
  size?: number;
  className?: string;
  color?: string;
  avatar?: string;
}

export function Mochi({ mood = "idle", size = 32, className = "", color = "#f0a3a8", avatar = "none" }: Props) {
  const accessory = accessories[avatar];
  const skin = `mochi-skin-${color.slice(1)}`;
  return (
    <svg viewBox="0 0 100 92" width={size} height={size * 0.92} data-mood={mood} className={`mochi shrink-0 overflow-visible ${className}`} aria-hidden="true">
      <defs>
        <linearGradient id={skin} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor={`color-mix(in oklab, ${color} 28%, white)`} />
          <stop offset="1" stopColor={color} />
        </linearGradient>
      </defs>
      <g className="mochi-body">
        <path d="M50 10c27 0 44 19 44 42 0 23-17 34-44 34S6 75 6 52c0-23 17-42 44-42Z" fill={`url(#${skin})`} />
        <g className="mochi-look">
          {accessory?.face}
          <g className="mochi-eyes" fill="#2b1517">
            {mood === "failed" ? (
              <path d="m30 45 10 8m0-8-10 8m30-8 10 8m0-8-10 8" stroke="#2b1517" strokeWidth="4" strokeLinecap="round" />
            ) : (
              <>
                <rect x="31" y="40" width="8" height="17" rx="4" />
                {/* La loupe grossit l'œil qu'elle recouvre. */}
                {avatar === "magnifier" ? <rect x="59" y="36.5" width="12" height="24" rx="6" /> : <rect x="61" y="40" width="8" height="17" rx="4" />}
              </>
            )}
          </g>
        </g>
        {accessory?.worn}
      </g>
    </svg>
  );
}
