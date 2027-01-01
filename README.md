# LAN Mapper

Production-oriented LAN mapper для поиска сетевых устройств и определения порта коммутатора по IP, DNS-имени или MAC.

## Возможности

- Сканирование подсетей и диапазонов IP.
- Поиск устройств по:
  - IP;
  - DNS-имени;
  - MAC.
- Определение:
  - hostname;
  - MAC;
  - open services;
  - switch IP;
  - switch port.
- Построение карты сети.
- Экспорт карты:
  - PNG;
  - Visio VDX;
  - CSV;
  - JSON;
  - SVG;
  - Graphviz DOT.
- Мониторинг устройств.
- Расширенный режим с настройками:
  - диапазоны;
  - SNMP community;
  - concurrency;
  - timeout;
  - export directory;
  - fallback probes;
  - nmap;
  - monitoring interval.

## Сборка

### Windows

```powershell
cargo build --release
ISCC installer\windows\InnoSetup.iss

### Linux

```bash
chmod +x installer/linux/build-deb.sh
./installer/linux/build-deb.sh

```bash
chmod +x installer/linux/build-rpm.sh
./installer/linux/build-rpm.sh
Если fpm нет:
```bash
# Debian/Ubuntu
sudo apt install ruby fpm
# Fedora/RHEL
sudo dnf install ruby fpm

```bash
chmod +x installer/linux/build-appimage.sh
./installer/linux/build-appimage.sh
Нужен linuxdeploy:
```bash
# Debian/Ubuntu
sudo apt install linuxdeploy
# Fedora
sudo dnf install linuxdeploy

### Makefile

make release
make windows
make deb
make rpm
make appimage

