# yayrs

[Jguer/yay](https://github.com/Jguer/yay) komut düzeninden esinlenen bağımsız Rust uygulaması. Arch Linux ve türevleri için. Go veya kurulu bir yay gerektirmez. Lisans GPL-3.0-or-later.

## Arch Linux ve EndeavourOS üzerinde kurulum

### 1. Gereken araçları kurun

Aşağıdaki komut sistemi de günceller. Rust ve Cargo zaten kuruluysa (örneğin rustup ile) komuttan `rust` paketini çıkarın.

```sh
sudo pacman -Syu --needed base-devel git curl rust
```

### 2. Kaynak kodu indirip derleyin

Bu aşamadan itibaren normal kullanıcı hesabınızı kullanın.

```sh
git clone https://github.com/Padrosum/yayrs.git
cd yayrs
cargo build --release --locked
```

### 3. Komutu hesabınıza kurun

```sh
install -Dm755 target/release/yayrs "$HOME/.local/bin/yayrs"
"$HOME/.local/bin/yayrs" --version
```

`yayrs --version` komutu bulunamıyorsa Bash veya Zsh için aşağıdaki satırı çalıştırın. Kalıcı olması için aynı satırı `~/.bashrc` veya `~/.zshrc` dosyanıza ekleyin.

```sh
export PATH="$HOME/.local/bin:$PATH"
```

Fish kullanıyorsanız bir kez `fish_add_path ~/.local/bin` çalıştırın.

### 4. Kurulumu sınayın

Bu komutlar paket kurmaz. İlki arama yapar, ikincisi kurulum planını gösterir.

```sh
yayrs -Ss yay-bin
yayrs -S --dry-run bash aur/yay-bin
```

**Dikkat** — Parametresiz `yayrs` sistem güncellemesi başlatır. Sadece güncellemeleri görmek için `yayrs -Qu` kullanın.

### yayrs'ı güncelleme

Klonladığınız `yayrs` dizininde çalıştırın.

```sh
git pull --ff-only
cargo build --release --locked && install -Dm755 target/release/yayrs "$HOME/.local/bin/yayrs"
```

## Kullanım

| Komut | İşlev |
|---|---|
| `yayrs firefox` | AUR üstte, resmî depolar altta. En alttaki sonuç 1, yukarı doğru 2, 3… Kurmak için bir veya daha fazla numara gir. Enter iptal eder. |
| `yayrs -Ss firefox` | Depo ve AUR araması. Kaynağı daraltmak için `--repo` veya `--aur` ekle. |
| `yayrs -Si aur/yay-bin` | AUR bilgisi ve bağımlılıklar |
| `yayrs -S --needed paket` | Önce depolara bak, bulamazsan AUR'a başvur. |
| `yayrs -Qu` | Yerel depo verisi ve canlı AUR verisiyle güncellemeleri listele. |
| `yayrs` veya `yayrs -Syu` | Önce depoları güncelle, ardından AUR yükseltmelerini işle. |
| `yayrs -Sua` | Yalnız AUR yükseltmeleri |
| `yayrs -Gp yay-bin` | AUR PKGBUILD dosyasını yazdır. `-G` kaynak dizinini indirir. |
| `yayrs -B ./dizin` | Yerel makepkg -s çalıştırır. Eksik depo bağımlılıkları kurulabilir. `-Bi` çıktıyı da kurar. |
| `yayrs -Ps` | Paket sayıları |
| `yayrs -Yc --dry-run` | Yetimleri listele. Önizleme seçeneği kaldırılırsa pacman -Rns çağrılır. |
| `yayrs -Qm`, `yayrs -Rns paket`, `yayrs -U dosya` | pacman'a iletilir. |

## İşlem sınırları

- İlk denemede `-S --dry-run` kullanın. Bu mod AUR RPC ve yerel pacman verisiyle plan çıkarır. Kaynak klonlamaz, PKGBUILD çalıştırmaz ve paket kurmaz. `-Syu --dry-run` veritabanlarını yenilemeden güncelleme listesi verir.
- AUR paketleri kullanıcınızın yetkileriyle kod çalıştırır. PKGBUILD ve ek dosyaları inceleyin. Onaydan önce geçici kaynak dizini gösterilir. `--noconfirm` inceleme onayını da atlar. Derleme yalıtılmış değildir.
- AUR bağımlılıkları ad ve sürüme göre çözülür, aynı paket tabanı bir kez derlenir. Çıktı adları pacman ile denetlenir. Ayrı pacman işlemleri tek bir atomik işlem oluşturmaz. Hata durumunda daha önce kurulmuş bağımlılıklar kalabilir.
- AUR yükseltmelerinde pacman-conf üzerinden IgnorePkg ve IgnoreGroup okunur. Geliştirme paketlerinin uzak Git değişiklikleri izlenmez. Sürüm denetimi AUR RPC sürümüne dayanır.
- Bu sürüm yay ile kısmen uyumludur. Sanal AUR sağlayıcılarını otomatik seçme, PKGBUILD fark geçmişi, kalıcı yay ayarları, AUR oylama ve tüm seçenek birleşimleri desteklenmez. Yerel derlemede AUR bağımlılıklarını önceden kurun.

## Doğrulama

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

Entegrasyon testleri geçici araçlarla çalışır. Gerçek sudo çağrısı veya sistem güncellemesi yapmaz.

## Terminal renkleri

Depolar turkuaz, AUR mor, yeni sürümler yeşil, eski sürümler ve uyarılar sarıdır. Yönlendirilen metin renksizdir. Tek komut için `NO_COLOR=1 yayrs -Qu` kullanabilirsiniz.
