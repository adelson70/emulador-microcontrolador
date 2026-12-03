//! Rede virtual do laboratório (Fase 3, docs/12).
//!
//! Dispositivos (ESP32 emulados, PCs virtuais, serviços) trocam quadros Ethernet por um switch
//! virtual. O roteador virtual dá IP por DHCP, resolve nomes, faz NAT para a internet pelos
//! sockets do PC e publica portas do PC para dentro do laboratório. Tem ainda ESP-NOW entre
//! dispositivos, um broker MQTT e um servidor HTTP virtuais, e um registro de eventos de pacote
//! para o modo Simulação. A ponte com a placa de rede real fica atrás da feature `ponte`.
//!
//! Tudo anda por um relógio de simulação em microssegundos (`Rede::avancar`); nada aqui cria
//! threads de rede próprias, só usa threads curtas para `connect` e DNS do PC.

#![deny(unsafe_code)]

pub mod dhcp;
pub mod dns;
pub mod espnow;
pub mod estacao;
pub mod eventos;
pub mod gateway;
pub mod http;
pub mod mqtt;
pub mod pcap;
pub mod pilha;
pub mod ponte;
pub mod quadro;
mod rede;
mod relay;
pub mod servico;
pub mod simulacao;
pub mod switch;
pub mod wifi;

pub use eventos::{EventoPacote, Protocolo};
pub use gateway::{Alcance, IdPublicacao, MAX_REMETENTES_UDP};
pub use rede::{
    ConfigRede, Destino80211, ErroRede, Falha, IdEstacao, IdServidor, Modo, Rede, TipoPorta,
    ATRASADOS_MAX, ATRASO_MAX_US,
};
pub use simulacao::{protocolo_de_nome, EstadoEvento, EventoSimulacao};
pub use switch::Porta;
