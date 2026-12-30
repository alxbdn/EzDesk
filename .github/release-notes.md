## Install

**From the Microsoft Store (recommended):** [Get EzDesk](https://apps.microsoft.com/detail/9MV9P36W441C). The Store version shows no security warning and updates automatically.

**From the zip file:**

1. Download `EzDesk.zip` below.
2. Right-click the zip file and select **Properties**. Select **Unblock**, then select **OK**.
3. Right-click the zip file and select **Extract All**. Select your **Documents** folder.
4. Open the folder and double-click **EzDesk.exe**.
5. If the numbered icon is not near the clock, click **^**. Drag the icon to the taskbar.
6. Right-click the icon and select **Start with Windows**.

When you update from the zip file, EzDesk keeps the **Start with Windows** setting.

### If Windows shows "Windows protected your PC"

Select **More info**, then **Run anyway**. `EzDesk.exe` has no code signature. GitHub Actions builds this zip file from the code in this repository. `EzDesk.zip.sha256` contains the SHA256 hash of the zip file.

### Other files

- `EzDesk.msix` is the package for the Microsoft Store submission. It has no signature. Do not install it directly.
- `EzDesk.intoto.jsonl` proves that GitHub Actions built the files from this repository.
- `ezdesk-reports.zip` contains the software bill of materials and the security and stress reports.

### Admin mode

Admin mode lets EzDesk work with windows that run as administrator. The `admin\` folder in the zip file contains it. The [admin mode guide](https://github.com/alxbdn/ezdesk/blob/main/docs/admin-mode.md) gives the steps.
