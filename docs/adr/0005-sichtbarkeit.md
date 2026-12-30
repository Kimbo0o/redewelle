# 0005: Tray-Symbol und Overlay

- Status: angenommen, Overlay unter GNOME steht im Prototyp noch aus
- Datum: 2026-12-30

## Kontext

Man soll sehen, dass whispr läuft und wann es zuhört.

## Entscheidung

- Ein Tray-Symbol zeigt den Zustand über die Farbe: grau bereit, rot hört zu, gelb verarbeitet.
- Ein kleines Overlay zeigt „Hört zu“ bzw. „Verarbeitet“. Es darf dem Zielprogramm nie den Fokus nehmen, sonst scheitert das Einfügen.
- Unter Linux spricht das Tray-Symbol das StatusNotifierItem-Protokoll direkt (`linux-ksni`), ohne libappindicator.

## Folgen

- GNOME zeigt Tray-Symbole nur mit der Erweiterung „AppIndicator and KStatusNotifierItem Support“.
- Wayland-Programme können ihre Fenster nicht selbst positionieren, der Ort des Overlays liegt also bei GNOME.
