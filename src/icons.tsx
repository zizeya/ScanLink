const paths = {
  scan: "M3 9V5q0-2 2-2h4m6 0h4q2 0 2 2v4m0 6v4q0 2-2 2h-4m-6 0H5q-2 0-2-2v-4M3 12h18M8 7v2m4-2v2m4-2v2M8 15v2m4-2v2m4-2v2",
  monitor: "M4 4h16q2 0 2 2v10q0 1-2 1H4q-2 0-2-2V6q0-2 2-2Zm4 17h8m-4-4v4M6 10.5h12",
  camera:
    "M3 7h4l2-3h6l2 3h4q1 0 1 2v9q0 2-2 2H4q-2 0-2-2V9q0-2 1-2ZM16 13a4 4 0 1 1-8 0 4 4 0 0 1 8 0Z",
  image:
    "M5 3h14q2 0 2 2v14q0 2-2 2H5q-2 0-2-2V5q0-2 2-2ZM3 17l5-5 3 3 5-6 5 6M10 8a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0Z",
  settings:
    "M3 6h4m4 0h10M3 12h10m4 0h4M3 18h4m4 0h10M11 6a2 2 0 1 1-4 0 2 2 0 0 1 4 0Zm6 6a2 2 0 1 1-4 0 2 2 0 0 1 4 0Zm-6 6a2 2 0 1 1-4 0 2 2 0 0 1 4 0Z",
  copy: "M9 8h10q2 0 2 2v9q0 2-2 2h-9q-2 0-2-2V10q0-2 1-2ZM4 15q-1 0-1-2V5q0-2 2-2h8q2 0 2 2",
  link: "M14 3h7v7M21 3 11 13m-1-9H5q-2 0-2 2v13q0 2 2 2h13q2 0 2-2v-5",
  back: "M20 12H4m7-7-7 7 7 7",
  history: "M3 11a9 9 0 1 1 2 7M3 5v6h6m3-4v6l3 2",
  close: "M6 6l12 12M6 18 18 6",
  arrow: "m9 6 6 6-6 6",
  keyboard:
    "M4 5h16q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7q0-2 2-2ZM6 9h.1m4 0h.1m4 0h.1m4 0h.1M6 12h.1m4 0h.1m4 0h.1m4 0h.1M8 15h8",
};
export type Glyph = keyof typeof paths;
export function Icon({ name, size = 20 }: { name: Glyph; size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden
    >
      <path d={paths[name]} />
    </svg>
  );
}
