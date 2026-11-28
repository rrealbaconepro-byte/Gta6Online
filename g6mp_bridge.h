#ifndef G6MP_BRIDGE_H
#define G6MP_BRIDGE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct G6mpClientHandle G6mpClientHandle;

typedef struct G6mpVec3 {
    float x;
    float y;
    float z;
} G6mpVec3;

typedef struct G6mpRotation {
    float yaw;
    float pitch;
    float roll;
} G6mpRotation;

typedef struct G6mpPlayerState {
    G6mpVec3 position;
    G6mpVec3 velocity;
    G6mpRotation rotation;
    uint16_t health;
    uint16_t armor;
    uint32_t weapon_hash;
    uint16_t flags;
    uint32_t vehicle_id;
    uint8_t seat_index;
} G6mpPlayerState;

typedef struct G6mpRemotePlayer {
    uint32_t player_id;
    G6mpPlayerState state;
} G6mpRemotePlayer;

G6mpClientHandle* g6mp_client_connect(const char* server_addr, const char* nickname);
int32_t g6mp_client_poll(G6mpClientHandle* handle);
int32_t g6mp_client_push_local_state(G6mpClientHandle* handle, const G6mpPlayerState* state);
int32_t g6mp_client_copy_remote_players(
    const G6mpClientHandle* handle,
    G6mpRemotePlayer* out_players,
    size_t max_count
);
int32_t g6mp_client_send_chat(G6mpClientHandle* handle, const char* text);
void g6mp_client_destroy(G6mpClientHandle* handle);

#ifdef __cplusplus
}
#endif

#endif /* G6MP_BRIDGE_H */
