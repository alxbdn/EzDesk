## Install

**From the Microsoft Store (recommended):** [Get EzDesk](https://apps.microsoft.com/detail/9MV9P36W441C). The Store version shows no security warning and updates automatically.

**With the installer:**

1. Download `EzDesk-setup.exe` below and open it.
2. Select **Normal**, or **Admin mode** to also move windows that run as administrator, such as Task Manager.
3. Select the three recommended settings, then select **Install**.

To update, open the new installer. It keeps your choices and replaces an admin mode that you installed from the zip file. To remove EzDesk, go to **Settings › Apps › Installed apps**.

### If Windows shows "Windows protected your PC"

Select **More info**, then **Run anyway**. The installer has no code signature. GitHub Actions builds it from the code in this repository. `EzDesk-setup.exe.sha256` contains its SHA256 hash.

### Other files

- `EzDesk.msix` is the package for the Microsoft Store submission. It has no signature. Do not install it directly.
- `EzDesk.intoto.jsonl` proves that GitHub Actions built the files from this repository.
- `ezdesk-reports.zip` contains the software bill of materials and the security and stress reports.
