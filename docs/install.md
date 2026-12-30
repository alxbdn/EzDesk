# Install EzDesk

EzDesk operates on Windows 11 and Windows 10. Its name was Desktop Switcher before version 1.2.

## Microsoft Store (recommended)

1. Open [EzDesk in the Microsoft Store](https://apps.microsoft.com/detail/9MV9P36W441C).
2. Select **Get**, then **Open**.

Microsoft signs the Store version, so Windows shows no warning. The app updates automatically.

EzDesk starts with Windows. To stop this, go to **Settings › Apps › Startup**.

## Zip file

1. [Download EzDesk.zip](https://github.com/alxbdn/ezdesk/releases/latest/download/EzDesk.zip).
2. Right-click the zip file and select **Properties**. Select **Unblock**, then select **OK**.
3. Right-click the zip file and select **Extract All**. Select your **Documents** folder, then select **Extract**.
4. Open the `EzDesk` folder and double-click **`EzDesk.exe`**.
5. Right-click the tray icon and select **Start with Windows**.

> **"Windows protected your PC"?** Select **More info**, then **Run anyway**. The exe has no code signature, so Windows does not recognize it. [GitHub Actions](../.github/workflows/release.yml) builds the zip from the code in this repository. Step 2 usually prevents the warning.

Keep the folder where you extracted it, because **Start with Windows** uses this location. If you move the folder, start `EzDesk.exe` once from the new location.

The zip also contains the VirtualDesktopAccessor DLLs for older Windows versions.

## Find the tray icon

If the numbered icon is not near the clock, click the **^** arrow next to the clock. Drag the icon to the taskbar.

## Admin mode

Windows does not let a normal app act on admin windows, for example Task Manager, installers, and admin terminals. [Admin mode](admin-mode.md) starts EzDesk with admin rights at sign-in, so it also works with these windows.
