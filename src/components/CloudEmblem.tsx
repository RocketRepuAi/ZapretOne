import type { ConnectionPhase } from "../types";

interface CloudEmblemProps {
  phase: ConnectionPhase;
}

export function CloudEmblem({ phase }: CloudEmblemProps) {
  const isConnected = phase === "connected";
  const isBusy =
    phase === "startingZapret" ||
    phase === "connectingCloudflare" ||
    phase === "probing" ||
    phase === "disconnecting";
  const isError = phase === "error";

  const dotPrimary = isConnected
    ? "#9ab36b"
    : isBusy
      ? "#d4a948"
      : isError
        ? "#e05a52"
        : "#c94b44";

  const dotSecondary = isConnected ? "#667843" : "#4a5248";

  return (
    <div className="relative flex items-center justify-center w-44 h-36">
      {/* Subtle radial glow when connected */}
      {isConnected && (
        <div
          className="absolute inset-4 rounded-full blur-2xl opacity-35 transition-opacity duration-500"
          style={{
            background: "radial-gradient(circle, #8aa858 0%, transparent 70%)",
          }}
        />
      )}

      <svg
        viewBox="0 0 180 140"
        className={`w-44 h-36 overflow-visible ${isConnected || isBusy ? "animate-float-slow" : ""}`}
        fill="none"
      >
        {/* Decorative orbital dots inspired by Cloudflare One Client */}
        <circle cx="32" cy="40" r="2.5" fill={dotPrimary} opacity="0.9" />
        <circle cx="48" cy="22" r="3" fill={dotPrimary} opacity="0.75" />
        <circle cx="132" cy="20" r="2.5" fill={dotSecondary} opacity="0.85" />
        <circle cx="150" cy="46" r="2.5" fill={dotSecondary} opacity="0.7" />
        <circle cx="144" cy="96" r="3" fill={dotPrimary} opacity="0.85" />
        <circle cx="118" cy="118" r="2" fill={dotSecondary} opacity="0.65" />
        <circle cx="64" cy="120" r="2.5" fill={dotSecondary} opacity="0.8" />
        <circle cx="38" cy="96" r="2.2" fill={dotPrimary} opacity="0.7" />
        <circle cx="90" cy="14" r="2" fill={dotSecondary} opacity="0.6" />

        {/* Cloud silhouette */}
        <defs>
          <linearGradient id="cloudFillConnected" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="#a7c077" />
            <stop offset="100%" stopColor="#6c8047" />
          </linearGradient>
          <linearGradient id="cloudFillIdle" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="#ffffff" />
            <stop offset="100%" stopColor="#d7dcd6" />
          </linearGradient>
        </defs>

        <path
          d="M57 98H126C139.255 98 150 87.255 150 74C150 61.81 140.912 51.744 129.138 50.207C125.733 36.885 113.654 27 99.25 27C83.14 27 69.92 39.39 68.56 55.15C66.6 54.41 64.48 54 62.25 54C52.17 54 44 62.17 44 72.25C44 72.7 44.02 73.14 44.05 73.58C38.12 76.2 34 82.12 34 89C34 94 37.5 98 44 98H57Z"
          fill={isConnected ? "url(#cloudFillConnected)" : "url(#cloudFillIdle)"}
          stroke={isConnected ? "#b8d08b" : "#3a4039"}
          strokeWidth="2.5"
          className="transition-all duration-500"
        />

        {/* Center icon inside cloud */}
        {isConnected ? (
          <path
            d="M80 71L89 80L106 61"
            stroke="#111311"
            strokeWidth="5"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        ) : isBusy ? (
          <g>
            <circle cx="80" cy="72" r="3.5" fill="#181b18">
              <animate
                attributeName="opacity"
                values="0.25;1;0.25"
                dur="1s"
                repeatCount="indefinite"
                begin="0s"
              />
            </circle>
            <circle cx="93" cy="72" r="3.5" fill="#181b18">
              <animate
                attributeName="opacity"
                values="0.25;1;0.25"
                dur="1s"
                repeatCount="indefinite"
                begin="0.2s"
              />
            </circle>
            <circle cx="106" cy="72" r="3.5" fill="#181b18">
              <animate
                attributeName="opacity"
                values="0.25;1;0.25"
                dur="1s"
                repeatCount="indefinite"
                begin="0.4s"
              />
            </circle>
          </g>
        ) : (
          <path
            d="M85 64L101 80M101 64L85 80"
            stroke="#161916"
            strokeWidth="4.5"
            strokeLinecap="round"
          />
        )}
      </svg>
    </div>
  );
}

export function BrandLogo() {
  return (
    <svg viewBox="0 0 36 28" className="w-8 h-6" fill="none">
      <defs>
        <linearGradient id="brandGradient" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stopColor="#9ab36b" />
          <stop offset="100%" stopColor="#667843" />
        </linearGradient>
      </defs>
      <path
        d="M9.5 23.5H27.5C31.09 23.5 34 20.59 34 17C34 13.71 31.55 10.99 28.38 10.57C27.46 6.97 24.2 4.3 20.31 4.3C15.96 4.3 12.39 7.64 12.02 11.9C11.49 11.7 10.92 11.59 10.32 11.59C7.6 11.59 5.4 13.8 5.4 16.52C5.4 16.64 5.4 16.76 5.41 16.88C3.81 17.59 2.7 19.19 2.7 21.05C2.7 22.4 3.65 23.5 5.4 23.5H9.5Z"
        fill="url(#brandGradient)"
      />
    </svg>
  );
}
