# 0005: Tray-Symbol und Overlay

- Status: angenommen, unter Fedora 45 mit GNOME 51 erprobt
- Datum: 2026-12-30

## Kontext

Man soll sehen, dass whispr läuft und wann es zuhört.

## Entscheidung

- Ein Tray-Symbol zeigt den Zustand über die Farbe: weiß bereit, rot hört zu, blau verarbeitet. Unter macOS färbt das System das Symbol für „bereit“ passend zur Menüleiste. Die Zustände unterscheiden sich auch in der Form.
- Ein kleines Overlay zeigt „Hört zu“ bzw. „Verarbeitet“. Es darf dem Zielprogramm nie den Fokus nehmen, sonst scheitert das Einfügen.
- Unter Linux laufen die Fenster über XWayland. Nur dort kann das Overlay den Fokus ablehnen und seinen Platz unten in der Mitte wählen.
- Das Symbol ist eine Schallwelle. Tray-Symbol und Overlay wurden aus je vier Entwürfen gewählt.
- Unter Linux spricht das Tray-Symbol das StatusNotifierItem-Protokoll direkt (`linux-ksni`), ohne libappindicator.

## Folgen

- GNOME zeigt Tray-Symbole nur mit der Erweiterung „AppIndicator and KStatusNotifierItem Support“.
- Bei gebrochener Bildschirmskalierung können die Fenster über XWayland leicht unscharf wirken.
- Als reines Wayland-Fenster erschien das Overlay in der Bildschirmmitte und nahm vermutlich den Fokus; der Text kam dann oft nicht im Zielprogramm an.
