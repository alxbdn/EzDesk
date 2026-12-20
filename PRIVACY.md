# Privacy policy: EzDesk (formerly Desktop Switcher)

*Last updated: November 11, 2026*

EzDesk **does not collect, store or send any personal data**.

- It has no account, no analytics, no telemetry and no ads.
- It doesn't connect to the internet. The only exception is the **Help** item in its tray menu, which opens this project's GitHub page in your web browser.
- It reads which virtual desktop is active. It watches the mouse when you hold a window by its title bar, and when you scroll on the taskbar. Thus it can move windows and change desktops. It does not read the keyboard.
- It never takes pictures of your screen or your windows.
- It writes only these items to disk:
  - a marker file, which records that EzDesk already showed the welcome notification
  - its settings (`%APPDATA%\EzDesk\settings.ini`)
  - a short log of start-up problems (`%TEMP%\EzDesk-debug.log`)
  - a "Run" entry in your user registry, if you select **Start with Windows** in the zip version

The source code is public: https://github.com/alxbdn/ezdesk

Questions: open an issue at https://github.com/alxbdn/ezdesk/issues
