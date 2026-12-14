# mesh-radar-wifi

*English: [README.md](README.md)*

**Ogni dispositivo Wi-Fi che hai già diventa un sensore di movimento.** Radar-Wifi rileva il
movimento in casa dal traffico Wi-Fi che c'è già. Un ESP32-C6 ascolta soltanto; i
trasmettitori sono i dispositivi che hai già (router, prese smart, telecamere). Ogni coppia
"trasmettitore → ascoltatore" è una linea che attraversa la casa, e un corpo che si muove
vicino a una linea cambia il canale radio di quella linea. Una pagina web disegna le linee
sulla pianta di casa e dice dove qualcosa si muove.

La *mesh* del nome è la rete di linee tra i tuoi dispositivi e l'ascoltatore. Non c'entra con
i sistemi Wi-Fi mesh: basta un router normale.

> **Sperimentale.** È un progetto di ricerca fatto in una sola casa, con un solo ascoltatore.
> Mostra dove il metodo funziona e dove no; non è un sensore di presenza su cui fare
> affidamento. Quello che si ottiene dipende da quanti dispositivi Wi-Fi fissi hai, da dove
> sono e da quanto bene l'ascoltatore li sente.

**[Prova la demo nel browser](https://deddroid.github.io/mesh-radar-wifi/)**: le pagine vere del portale su una casa d'esempio,
con una persona da trascinare da una stanza all'altra. I dati sono simulati dalla sola
geometria (una linea reagisce quando un corpo in movimento le passa vicino): mostra l'idea,
non quello che dà una casa vera con muri e dispositivi deboli. Le misure sono più sotto.

![La vista di configurazione con la pianta d'esempio](docs/portal-setup.jpg)

*La vista di configurazione del portale con la casa d'esempio inclusa nel progetto.*

## Come funziona

| Parte | Che cos'è | Cartella |
|---|---|---|
| `csi-listener` | Firmware per la Waveshare ESP32-C6-LCD-1.47. Ascolta un canale a 2,4 GHz e trasmette, per ogni frame sentito, chi l'ha mandato, a chi, la forza del segnale e lo stato del canale (CSI). | [`firmware/csi-listener`](firmware/csi-listener) |
| `csi-view` | Programma per PC (Rust). Legge l'ascoltatore via USB o Wi-Fi, raggruppa i frame per coppia trasmettitore → ricevitore, calcola due misure di movimento per coppia, le mostra dal vivo, registra e fa trasmettere i dispositivi silenziosi. Funziona con finestra o come servizio. | [`csi-view`](csi-view) |
| `radar-portal` | Piccolo server web per la rete di casa (Rust). Pianta, posizione dei dispositivi, mappa del movimento dal vivo, taratura camminando in ogni stanza. | [`portal`](portal) |

Il formato delle righe tra ascoltatore e PC è in [`docs/PROTOCOL.md`](docs/PROTOCOL.md).

Tre idee lo tengono insieme:

- **Non si aggiunge nulla alla rete.** Mentre ascolta, l'ascoltatore non trasmette mai; usa i
  frame che i tuoi dispositivi scambiano comunque con il router.
- **Una linea per coppia.** I frame si tengono separati per trasmettitore *e* ricevitore,
  perché lo stesso router che parla a due dispositivi è due percorsi radio diversi.
- **Ai dispositivi silenziosi si chiede di parlare.** Una presa smart manda un frame ogni
  qualche secondo. Dal PC, un byte UDP alla sua porta "discard" cinque volte al secondo la fa
  rispondere "porta non raggiungibile": un frame che l'ascoltatore sente.

## Che cosa è stato misurato

Tutto in un solo appartamento, con un solo ascoltatore (prima in uno studio, poi in corridoio
a 1,6 m dal router), tra il 26 novembre e il 4 dicembre 2026. Dietro questo progetto ci sono
solo questi numeri.

| Domanda | Risultato |
|---|---|
| Camminare attraverso una linea si vede? | Sì. Router → telecamera, 60 s per fase: variazione di ampiezza 8,1% da fermi, 26,9% camminando attraverso, 12,6% fuori dalla stanza; turbolenza 4,2 → 13,2. Le linee che non incrociavano il percorso sono rimaste a 3,4–4,3%. |
| Quanti frame sente l'ascoltatore? | 250–400 al secondo su un canale 6 trafficato; 20–90 coppie alla volta. Qui solo i frame 11g e 11n (HT) portano un CSI utilizzabile. |
| Quanti dispositivi diventano linee utili? | Di 31 dispositivi messi sulla pianta, 26 sono stati sentiti per più del 95% del tempo e 22 hanno dato un valore di movimento per più del 90% del tempo, con lo stimolo attivo. |
| Che cosa decide se un dispositivo si sente? | Il segnale all'ascoltatore, non la distanza: sopra circa −72 dBm ogni frame viene decodificato, sotto −83 dBm circa uno su venti. |
| La distanza si può leggere dalla forza del segnale? | No. Con le posizioni vere di 14 trasmettitori l'errore mediano è stato del 197%. |
| Quanto costa all'ESP32? | Circa il 24% della CPU a 400 frame al secondo. Via Wi-Fi un frame arriva al PC con un ritardo mediano di 16 ms sopra il più veloce (74 ms al 99° percentile). |

**Non ancora misurato:** quante volte la stanza indicata dal portale è quella giusta. La stima
della stanza e la mappa del movimento sono state provate solo con registrazioni vere a casa
ferma e con camminate simulate, quindi non si dichiara nessuna percentuale di precisione.

## Limiti

- **Dipende dai tuoi dispositivi.** Una stanza senza un trasmettitore fisso dall'altra parte
  non ha linee che la attraversano ed è cieca. Più dispositivi fissi sparsi per casa vogliono
  dire più linee.
- **Un solo ascoltatore dà linee, non posizioni.** Dice che qualcosa si muove vicino a una
  linea e, con una taratura, in quale stanza probabilmente. Non sa collocare una persona lungo
  la linea. Un ricevitore a un'antenna su un canale da 20 MHz ha una risoluzione in distanza
  di circa 7,5 m e nessun senso della direzione: le nuvole di punti 3D che si vedono online
  non vengono da questo tipo di hardware.
- **Solo 2,4 GHz.** L'ESP32-C6 non sente i 5 GHz; i dispositivi su una rete a 5 GHz sono
  invisibili.
- **Alcuni dispositivi non si sentono mai** come trasmettitori anche se sono in rete (qui due
  TV e un citofono); la causa non è nota.
- **Conta tutto ciò che si muove:** un animale, un ventilatore, un robot aspirapolvere.
  Distinguerli da una persona non è stato tentato.
- **La taratura vale per una disposizione.** Spostare l'ascoltatore o i mobili vuol dire
  registrare di nuovo la casa ferma e le camminate.
- **I nomi dei dispositivi richiedono un router OpenWrt** raggiungibile via SSH (vedi
  [`csi-view`](csi-view)). Senza, i programmi lavorano con gli indirizzi MAC e lo stimolo è
  spento.
- **Una scheda, un sistema.** Provato solo sulla Waveshare ESP32-C6-LCD-1.47 e su Linux.

## Che cosa serve

- Una Waveshare ESP32-C6-LCD-1.47 (per altre schede ESP32-C6 va cambiato il codice di display
  e LED).
- Un PC Linux che resta acceso, per `csi-view`. Il portale può girare sullo stesso PC o altrove.
- [ESP-IDF](https://docs.espressif.com/projects/esp-idf/) v6.1.1 per il firmware e Rust
  (1.95 o più recente) per i due programmi.
- Una rete Wi-Fi a 2,4 GHz con qualche dispositivo fisso collegato.

## Avvio rapido

```bash
git clone https://github.com/deddroid/mesh-radar-wifi && cd mesh-radar-wifi

# 1. Firmware: compila e carica via USB
cd firmware/csi-listener
. ~/esp/esp-idf/export.sh
idf.py set-target esp32c6 && idf.py build && idf.py -p /dev/ttyACM0 flash

# 2. Portale: parte con una casa d'esempio
cd ../../portal
cargo run --release -- --listen 127.0.0.1:8090 --data plan.json

# 3. Visualizzatore: legge l'ascoltatore via USB e alimenta il portale
cd ../csi-view
cargo run --release -- --port /dev/ttyACM0 --portal 127.0.0.1:8090 --no-names
```

Apri <http://127.0.0.1:8090>. Poi, in quest'ordine: fai tua la pianta e metti i tuoi dispositivi
([`portal/README.md`](portal/README.md), "Your own plan"); dai all'ascoltatore il tuo Wi-Fi,
così gli basta un caricatore ([`firmware/csi-listener/README.md`](firmware/csi-listener/README.md));
configura i nomi dal router, così i dispositivi silenziosi vengono stimolati
([`csi-view/README.md`](csi-view/README.md)); registra la casa ferma e una camminata per
stanza da Configura → Taratura.

I README delle tre parti e il protocollo sono in inglese. Le pagine del portale e
dell'ascoltatore sono in inglese e in italiano.

**Home Assistant.** Il portale può pubblicare il movimento via MQTT con la discovery: il movimento
in casa e in ogni stanza ben coperta, il livello di movimento e lo stato dell'ascoltatore
compaiono come entità di un dispositivo "Radar-Wifi" ([`portal/README.md`](portal/README.md),
"Home Assistant").

## I tuoi dati restano tuoi

Niente esce dalla rete di casa: non c'è cloud, non c'è account, non c'è telemetria. Le
registrazioni e la pianta contengono gli indirizzi MAC e i nomi dei tuoi dispositivi, per
questo il repository ignora le cartelle `recordings/` e `local/`: tieni lì la tua pianta e i
tuoi file di servizio.
Con Home Assistant il movimento va solo al tuo broker MQTT; il respiro non viene calcolato e gli
indirizzi dei dispositivi non vengono inviati.

## Crediti e licenza

Radar-Wifi è software libero sotto la [GNU General Public License v3 o successiva](LICENSE).
Le idee e i progetti su cui si basa, e il codice preso da altri, sono in
[CREDITS.md](CREDITS.md). Le modifiche sono elencate in [CHANGELOG.md](CHANGELOG.md).

Idea, casa e misure: Daniele ([deddroid](https://github.com/deddroid)). Codice e
documentazione scritti con Claude (Anthropic).
