export const OFFSCREEN_TITLE = "Scrolled out of view inside its scrolling parent at this offset. Not expected in a build when comparing.";

export function OffscreenBadge(props: { testid: string }) {
  return (
    <span class="offscreen-badge" data-testid={props.testid} title={OFFSCREEN_TITLE}>
      <span aria-hidden="true">scrolled out</span>
      <span class="sr-only">{OFFSCREEN_TITLE}</span>
    </span>
  );
}
