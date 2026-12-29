/* Essai de la bibliothèque depuis un vrai programme C.
 * Usage : essai BIBLIOTHEQUE DRONE.toml PETIT.toml [BETAFLIGHT REGLAGES DOSSIER]
 * Sans Betaflight : contrat et erreurs. Avec : un vol, puis 20 ouvertures et fermetures. */
#define _GNU_SOURCE
#include "drone_sim.h"
#include <arpa/inet.h>
#include <dlfcn.h>
#include <errno.h>
#include <pthread.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

/* Mêmes valeurs que dans src/types.rs. */
_Static_assert(sizeof(DsSeatState) == 232, "DsSeatState");
_Static_assert(offsetof(DsSeatState, position_m) == 24, "position_m");
_Static_assert(offsetof(DsSeatState, battery_v) == 136, "battery_v");
_Static_assert(offsetof(DsSeatState, channels) == 188, "channels");
_Static_assert(offsetof(DsSeatState, weather_time_s) == 224, "weather_time_s");
_Static_assert(sizeof(DsWeather) == 128, "DsWeather");
_Static_assert(offsetof(DsWeather, shelter) == 88, "shelter");
_Static_assert(sizeof(DsGameState) == 208, "DsGameState");
_Static_assert(offsetof(DsGameState, has_delta) == 56, "has_delta");
_Static_assert(offsetof(DsGameState, flight_s) == 88, "flight_s");
_Static_assert(offsetof(DsGameState, ghost_position_m) == 120, "ghost_position_m");
_Static_assert(offsetof(DsGameState, lesson_step) == 184, "lesson_step");
_Static_assert(sizeof(DsModeInfo) == 1072, "DsModeInfo");
_Static_assert(sizeof(DsProgress) == 24, "DsProgress");
_Static_assert(sizeof(DsLessonZone) == 56, "DsLessonZone");
_Static_assert(sizeof(DsRecordQuery) == 64, "DsRecordQuery");
_Static_assert(sizeof(DsWorld) == 2720, "DsWorld");
_Static_assert(offsetof(DsWorld, about_fr) == 320, "about_fr");
_Static_assert(sizeof(DsRecord) == 40, "DsRecord");
_Static_assert(sizeof(DsEvent) == 344, "DsEvent");
_Static_assert(offsetof(DsEvent, text) == 88, "text");
_Static_assert(sizeof(DsStats) == 104, "DsStats");
_Static_assert(sizeof(DsDamage) == 232, "DsDamage");
_Static_assert(sizeof(DsBench) == 20, "DsBench");
_Static_assert(sizeof(DsVehicle) == 72, "DsVehicle");
_Static_assert(sizeof(DsEnvironment) == 64, "DsEnvironment");
_Static_assert(sizeof(DsMesh) == 40, "DsMesh");
_Static_assert(sizeof(DsInstance) == 80, "DsInstance");
_Static_assert(sizeof(DsCapsule) == 72, "DsCapsule");
_Static_assert(sizeof(DsGate) == 72, "DsGate");
_Static_assert(sizeof(DsMap) == 112, "DsMap");
_Static_assert(sizeof(DsPackageView) == 200, "DsPackageView");
_Static_assert(sizeof(DsRadioState) == 480, "DsRadioState");
_Static_assert(sizeof(DsOutlook) == 12, "DsOutlook");
_Static_assert(sizeof(DsDevice) == 312, "DsDevice");
_Static_assert(sizeof(DsControlsView) == 2860, "DsControlsView");
_Static_assert(sizeof(DsTuning) == 80, "DsTuning");
_Static_assert(sizeof(DsTuningVersion) == 16, "DsTuningVersion");
_Static_assert(sizeof(DsTunerView) == 280, "DsTunerView");
_Static_assert(offsetof(DsControlsView, note) == 2600 && offsetof(DsControlsView, detail) == 2604, "note");
_Static_assert(sizeof(DsContent) == 88, "DsContent");
_Static_assert(sizeof(DsWorkshopReport) == 136, "DsWorkshopReport");
_Static_assert(sizeof(DsWorkshopFinding) == 32, "DsWorkshopFinding");
_Static_assert(sizeof(DsWorkshopDrone) == 272, "DsWorkshopDrone");
_Static_assert(sizeof(DsWorkshopPart) == 120, "DsWorkshopPart");
_Static_assert(sizeof(DsWorkshopView) == 1104, "DsWorkshopView");
_Static_assert(sizeof(DsWorkshopShape) == 40, "DsWorkshopShape");
_Static_assert(sizeof(DsWorkshopPiece) == 96, "DsWorkshopPiece");
_Static_assert(sizeof(DsWorkshopModel) == 40, "DsWorkshopModel");
_Static_assert(sizeof(DsCatalogView) == 16, "DsCatalogView");
_Static_assert(sizeof(DsExtension) == 136, "DsExtension");
_Static_assert(sizeof(DsExtensionsView) == 16, "DsExtensionsView");
_Static_assert(sizeof(DsOpponent) == 48, "DsOpponent");
_Static_assert(sizeof(DsRaceSeat) == 128, "DsRaceSeat");
_Static_assert(sizeof(DsRace) == 24 + 4 * 128, "DsRace");
_Static_assert(sizeof(DsDuelSeat) == 184, "DsDuelSeat");
_Static_assert(sizeof(DsDuel) == 32 + 2 * 184 + 2 * 40, "DsDuel");

static const DsApi *api;
static DsSession *s;

#define VERIFIER(x)                                                                                \
  do {                                                                                             \
    if (!(x)) {                                                                                    \
      char m[512] = "";                                                                            \
      if (s) api->last_error(s, m, sizeof m);                                                      \
      fprintf(stderr, "ligne %d : %s\n%s\n", __LINE__, #x, m);                                     \
      exit(1);                                                                                     \
    }                                                                                              \
  } while (0)

static double maintenant(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec + 1e-9 * t.tv_nsec;
}

static void dormir(double secondes) {
  struct timespec t = {(time_t)secondes, (long)((secondes - (time_t)secondes) * 1e9)};
  nanosleep(&t, NULL);
}

static char *lire(const char *chemin, size_t *n) {
  FILE *f = fopen(chemin, "rb");
  if (!f) exit(2);
  char *b = malloc(1 << 20);
  *n = fread(b, 1, 1 << 20, f);
  fclose(f);
  return b;
}

/* Portique de 4 m, à 1 m du sol, 1 m devant le départ : vers l'est, puis en retour. */
#define PORTIQUE                                                                                   \
  "{\"schema\":1,\"start\":{\"position_m\":[0,0,0],\"azimuth_deg\":0},\"gates\":[{\"id\":\"a\","        \
  "\"kind\":\"gate\",\"center_m\":[1,0,3],\"azimuth_deg\":0,\"tilt_deg\":0,\"width_m\":4,"              \
  "\"height_m\":6}],\"finish\":0,\"default_laps\":1,\"passes\":[{\"gate\":\"a\",\"direction\":1}"
static const char PARCOURS[] = PORTIQUE ",{\"gate\":\"a\",\"direction\":-1}]}";
static const char UN_PASSAGE[] = PORTIQUE "]}";

static char joueur[] = "/tmp/essai-atelier-XXXXXX"; /* dossier du joueur */
#define COMPOSE "local/generic-5in-2"
static uint32_t vus, jeu; /* genres d'événements, puis événements du jeu */
static int reseau[2]; /* DS_EVENT_NETWORK reçus, par DS_NETWORK_* */
static int garde[3]; /* DS_EVENT_FC_SAVED reçus, par DS_SAVED_* */
static void evenements(void) {
  DsEvent e[8];
  uint32_t n;
  do {
    VERIFIER(api->poll_events(s, e, 8, &n) == DS_OK);
    for (uint32_t i = 0; i < n; i++) {
      vus |= 1u << e[i].kind;
      if (e[i].kind == DS_EVENT_GAME) jeu |= 1u << e[i].object;
      if (e[i].kind == DS_EVENT_NETWORK) reseau[e[i].object]++;
      if (e[i].kind == DS_EVENT_FC_SAVED) garde[e[i].object]++;
      if (e[i].text[0]) printf("  pas %llu : %s\n", (unsigned long long)e[i].step, e[i].text);
    }
  } while (n == 8);
}
#define VU(kind) (vus >> (kind) & 1)
#define JEU(event) (jeu >> (event) & 1)

static void ouvrir(const char *toml, size_t n) {
  VERIFIER(api->create(NULL, &s) == DS_OK && s);
  VERIFIER(api->set_vehicle(s, 0, (const uint8_t *)toml, n) == DS_OK);
}

static void contrat(const char *toml, size_t n) {
  uint32_t demande = 0;
  DsSeatState etat;
  ouvrir(toml, n);
  VERIFIER(api->create(NULL, NULL) == DS_ERROR_ARGUMENT);
  VERIFIER(api->reset(NULL, 0) == DS_ERROR_ARGUMENT);
  VERIFIER(api->reset(s, 1) == DS_ERROR_ARGUMENT);
  VERIFIER(api->reset(s, 0) == DS_ERROR_STATE);
  VERIFIER(api->sample(s, 0, 0.0, &etat) == DS_ERROR_STATE);
  VERIFIER(api->set_vehicle(s, 0, (const uint8_t *)"rien", 4) == DS_ERROR_FAILED);
  char court[8];
  size_t long_total = api->last_error(s, court, sizeof court);
  VERIFIER(long_total > 7 && strlen(court) <= 7);
  DsEnvironment mars = {3.71, 0.02, 240.0, 1.0, 1.0, {0, 0, 0}};
  VERIFIER(api->set_environment(s, &mars) == DS_OK);
  mars.rho = -1;
  VERIFIER(api->set_environment(s, &mars) == DS_ERROR_ARGUMENT);
  DsDamage degats;
  VERIFIER(api->set_damage(s, 3) == DS_ERROR_ARGUMENT);
  VERIFIER(api->set_damage(s, DS_DAMAGE_REALISTIC) == DS_OK);
  VERIFIER(api->set_damage(s, DS_DAMAGE_SIMPLIFIED) == DS_OK);
  VERIFIER(api->repair(s, 0) == DS_ERROR_STATE);
  VERIFIER(api->mend(s, 0) == DS_ERROR_STATE && api->upright(s, 0) == DS_ERROR_STATE);
  VERIFIER(api->get_damage(s, 0, &degats) == DS_ERROR_STATE);
  /* Un décor piégé est refusé par un événement, et la session reste utilisable. */
  VERIFIER(api->load_map(s, (const uint8_t *)"piege", 5, NULL, 0, NULL, &demande) == DS_OK);
  for (int k = 0; k < 200 && !VU(DS_EVENT_REQUEST_FAILED); k++) evenements(), dormir(0.01);
  VERIFIER(VU(DS_EVENT_REQUEST_FAILED));
  vus = 0;
  VERIFIER(api->load_map(s, NULL, 0, (const uint8_t *)PARCOURS, strlen(PARCOURS), NULL, &demande) == DS_OK);
  for (int k = 0; k < 200 && !VU(DS_EVENT_REQUEST_DONE); k++) evenements(), dormir(0.01);
  VERIFIER(VU(DS_EVENT_REQUEST_DONE));
  /* Réglages absents : refusés tout de suite, avec leur nom, avant de lancer quoi que ce soit. */
  char refus[256];
  VERIFIER(api->start(s, "/absent.elf", "/absent.txt", "/tmp", 1) == DS_ERROR_FAILED);
  api->last_error(s, refus, sizeof refus);
  VERIFIER(strstr(refus, "/absent.txt"));
  DsRadioState radio;
  VERIFIER(api->get_radio_state(s, &radio) == DS_OK);
  VERIFIER(radio.resume_block == DS_RESUME_NONE && !radio.resume_disarms && !radio.pause_presses && !radio.respawn_presses);
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
  VERIFIER(api->destroy(NULL) == DS_OK);
}

static int proche(double a, double b) { return a - b < 1e-9 && b - a < 1e-9; }

/* Fiche lue par le jeu : caméra, taille, dégâts possibles. */
static void drones(const char *toml, size_t n, const char *petit, size_t m) {
  DsVehicle v;
  VERIFIER(api->create(NULL, &s) == DS_OK);
  VERIFIER(api->get_vehicle(s, 0, &v) == DS_ERROR_STATE);
  VERIFIER(api->set_vehicle(s, 0, (const uint8_t *)toml, n) == DS_OK);
  VERIFIER(api->get_vehicle(s, 1, &v) == DS_ERROR_ARGUMENT);
  VERIFIER(api->get_vehicle(s, 0, NULL) == DS_ERROR_ARGUMENT);
  VERIFIER(api->get_vehicle(s, 0, &v) == DS_OK);
  VERIFIER(proche(v.camera_pos_m[0], 0.07) && proche(v.camera_pos_m[2], 0.01));
  VERIFIER(proche(v.camera_tilt_rad, 0.436) && proche(v.camera_fov_rad, 2.09));
  VERIFIER(v.diameter_m > 0.30 && v.diameter_m < 0.40 && v.can_be_damaged == 1);
  VERIFIER(v.hover_rad_s > 1050 && v.hover_rad_s < 1075);
  VERIFIER(api->set_vehicle(s, 0, (const uint8_t *)petit, m) == DS_OK);
  VERIFIER(api->get_vehicle(s, 0, &v) == DS_OK);
  VERIFIER(proche(v.camera_pos_m[0], 0.018) && proche(v.camera_pos_m[2], 0.012));
  VERIFIER(v.diameter_m > 0.08 && v.diameter_m < 0.12 && v.can_be_damaged == 0);
  VERIFIER(v.hover_rad_s > 3838 && v.hover_rad_s < 3908);
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
}

/* Carré de `n` × `n` cases de `pas` mètres. */
static DsMesh nappe(uint32_t n, float pas) {
  float *v = malloc((n + 1) * (n + 1) * 3 * sizeof *v), *q = v;
  uint32_t *t = malloc(n * n * 6 * sizeof *t), *r = t;
  for (uint32_t i = 0; i <= n; i++)
    for (uint32_t j = 0; j <= n; j++) *q++ = i * pas, *q++ = j * pas, *q++ = 0;
  for (uint32_t i = 0; i < n; i++)
    for (uint32_t j = 0; j < n; j++) {
      uint32_t a = i * (n + 1) + j, b = a + n + 1;
      *r++ = a, *r++ = b, *r++ = b + 1, *r++ = a, *r++ = b + 1, *r++ = a + 1;
    }
  return (DsMesh){"nappe", v, t, (n + 1) * (n + 1), n * n * 2, 0, 0};
}

/* Écrit une carte, la recharge, et vérifie les refus. */
static void carte(const char *toml, size_t n) {
  char dossier[] = "/tmp/essai-carte-XXXXXX", d[64], c[64], erreur[256];
  VERIFIER(mkdtemp(dossier));
  snprintf(d, sizeof d, "%s/decor.dscol", dossier);
  snprintf(c, sizeof c, "%s/course.json", dossier);
  DsMaterial matiere = {0.3, 0.5};
  DsMesh maille = nappe(20, 0.06f);
  DsInstance pose = {7, {0, 0, 0}, {1, 0, 0, 0}, 1, 0, 0};
  DsCapsule cable = {{{0, 0, 3}, {5, 0, 3}}, 0.01, 8, 0, 0};
  DsGate portique = {"a", {3, 0, 1.5}, 0, 0, 2, 2, DS_GATE, DS_SIDE_NONE};
  DsPass passage = {0, 1};
  DsMap m = {&matiere, &maille, &pose, &cable, &portique, &passage, {0, 0, 0}, 90, 1, 1, 1, 1, 1, 1, 0, 3};
  VERIFIER(api->write_map(&m, d, c, erreur, sizeof erreur) == DS_OK && !erreur[0]);
  size_t nd, nc;
  char *od = lire(d, &nd), *oc = lire(c, &nc);
  uint32_t demande;
  ouvrir(toml, n);
  VERIFIER(api->load_map(s, (uint8_t *)od, nd, (uint8_t *)oc, nc, NULL, &demande) == DS_OK);
  for (vus = 0; !VU(DS_EVENT_REQUEST_DONE);) {
    evenements(), dormir(0.01);
    VERIFIER(!VU(DS_EVENT_REQUEST_FAILED));
  }
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
  unlink(d), unlink(c);
  /* Triangles de 1 cm : le calcul ne suivrait pas. Le maillage est nommé, rien n'est écrit. */
  DsMesh fine = nappe(60, 0.01f);
  m.meshes = &fine;
  VERIFIER(api->write_map(&m, d, c, erreur, sizeof erreur) == DS_ERROR_FAILED);
  VERIFIER(strstr(erreur, "nappe") && access(d, F_OK) != 0 && access(c, F_OK) != 0);
  /* Le même, posé dix fois plus grand, convient. */
  pose.scale = 10;
  VERIFIER(api->write_map(&m, d, c, erreur, sizeof erreur) == DS_OK);
  unlink(d), unlink(c), rmdir(dossier);
  passage.gate = 5;
  VERIFIER(api->write_map(&m, d, c, erreur, sizeof erreur) == DS_ERROR_FAILED);
  VERIFIER(api->write_map(NULL, d, c, erreur, sizeof erreur) == DS_ERROR_ARGUMENT);
  free(od), free(oc);
  free((void *)maille.vertices), free((void *)maille.triangles);
  free((void *)fine.vertices), free((void *)fine.triangles);
}

/* Paquet écrit par drone-map : lu, chargé avec son empreinte, refusé avec une autre. */
static void paquet(const char *toml, size_t n, const char *dossier) {
  DsPackage *p = NULL;
  DsPackageView v;
  char erreur[256] = "";
  uint32_t demande;
  VERIFIER(api->open_package("/absent", &p, erreur, sizeof erreur) == DS_ERROR_FAILED && !p && erreur[0]);
  VERIFIER(api->open_package(NULL, &p, NULL, 0) == DS_ERROR_ARGUMENT);
  VERIFIER(api->package_view(NULL, &v) == DS_ERROR_ARGUMENT);
  VERIFIER(api->open_package(dossier, &p, erreur, sizeof erreur) == DS_OK && p && !erreur[0]);
  VERIFIER(api->package_view(p, &v) == DS_OK);
  VERIFIER(!strcmp(v.content_id, "local/essai") && !strcmp(v.version, "") && !v.validated);
  VERIFIER(v.map.pass_count == 10 && !strcmp(v.map.gates[v.map.passes[9].gate].id, "g10"));
  VERIFIER(v.map.instance_count == v.map.gate_count + 1 && v.map.meshes[0].triangle_count == 12);
  ouvrir(toml, n);
  for (int faux = 1; faux >= 0; faux--) {
    v.map_hash[31] ^= faux;
    VERIFIER(api->load_map(s, v.dscol, v.dscol_len, v.course, v.course_len, v.map_hash, &demande) == DS_OK);
    v.map_hash[31] ^= faux;
    for (vus = 0; !VU(DS_EVENT_REQUEST_DONE) && !VU(DS_EVENT_REQUEST_FAILED);) evenements(), dormir(0.01);
    VERIFIER(VU(faux ? DS_EVENT_REQUEST_FAILED : DS_EVENT_REQUEST_DONE));
  }
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
  VERIFIER(api->close_package(p) == DS_OK && api->close_package(NULL) == DS_OK);
}

/* Demande refusée : le message cite `mot`, et le drone choisi avant reste. */
static void refuse_drone(const DsCatalog *c, const char *id, const char *mot) {
  DsVehicle avant, apres;
  char m[512];
  VERIFIER(api->get_vehicle(s, 0, &avant) == DS_OK);
  VERIFIER(api->choose_vehicle(s, 0, c, id) == DS_ERROR_FAILED);
  api->last_error(s, m, sizeof m);
  VERIFIER(strstr(m, mot));
  VERIFIER(api->get_vehicle(s, 0, &apres) == DS_OK && !memcmp(&avant, &apres, sizeof avant));
}

static void refuse_carte(const DsCatalog *c, const char *id, const char *mot) {
  DsPackage *p = (DsPackage *)&p; /* doit revenir à NULL */
  char m[512] = "";
  VERIFIER(api->open_map(c, id, &p, m, sizeof m) == DS_ERROR_FAILED && !p && strstr(m, mot));
}

static void *ouvrir_anneau(void *c) {
  DsPackage *p = NULL;
  return api->open_map(c, "anneau-10", &p, NULL, 0) == DS_OK ? p : NULL;
}

static void catalogue(const char *toml, size_t n, const char *base) {
  DsCatalog *c = (DsCatalog *)&c;
  DsCatalogView v;
  DsVehicle court, complet;
  DsPackage *p = NULL;
  DsPackageView carte;
  char erreur[512] = "", petit[8];
  VERIFIER(api->open_catalog("/absent", &c, erreur, sizeof erreur) == DS_ERROR_FAILED && !c);
  VERIFIER(strstr(erreur, "/absent"));
  VERIFIER(api->open_catalog("/absent", &c, petit, sizeof petit) == DS_ERROR_FAILED && strlen(petit) <= 7);
  VERIFIER(api->open_catalog(NULL, &c, NULL, 0) == DS_ERROR_ARGUMENT);
  VERIFIER(api->open_catalog(base, NULL, NULL, 0) == DS_ERROR_ARGUMENT);
  VERIFIER(api->open_catalog(base, &c, erreur, sizeof erreur) == DS_OK && c && !erreur[0]);
  VERIFIER(api->catalog_view(NULL, &v) == DS_ERROR_ARGUMENT);
  VERIFIER(api->catalog_view(c, NULL) == DS_ERROR_ARGUMENT);
  VERIFIER(api->catalog_view(c, &v) == DS_OK && v.count == 35);
  VERIFIER(!strcmp(v.contents[0].id, "etherfpv.base/5inch-6s") && !strcmp(v.contents[0].kind, "drone"));
  VERIFIER(!strcmp(v.contents[0].title_fr, "5 pouces 6S") && !strcmp(v.contents[0].title_en, "5-inch 6S"));
  VERIFIER(!strcmp(v.contents[6].kind, "map") && !strcmp(v.contents[7].kind, "weather"));
  VERIFIER(!strcmp(v.contents[13].id, "etherfpv.base/canicule") && !strcmp(v.contents[13].title_fr, "Canicule"));
  VERIFIER(!strcmp(v.contents[14].id, "etherfpv.base/pluie") && !strcmp(v.contents[16].id, "etherfpv.base/neige"));
  VERIFIER(!strcmp(v.contents[17].id, "etherfpv.base/contre-la-montre") && !strcmp(v.contents[18].id, "etherfpv.base/course-ordinateur"));
  VERIFIER(!strcmp(v.contents[19].id, "etherfpv.base/duel-ordinateur"));
  VERIFIER(!strcmp(v.contents[21].id, "etherfpv.base/terrain-ecole"));
  for (int k = 22; k < 27; k++) VERIFIER(!strcmp(v.contents[k].kind, "lesson"));
  for (uint32_t k = 0; k < v.count; k++) {
    const DsContent *un = &v.contents[k];
    VERIFIER(un->state == DS_CONTENT_AVAILABLE && !un->problem[0] && !un->calibrated && !strcmp(un->version, "1.14.0"));
    /* L'anneau et le bando proposent des ambiances ; la première est celle par défaut. */
    VERIFIER(un->look_count == (k == 3 || k == 4 ? 3 : 0));
    /* Les deux cartes fermées sont faites pour le petit drone. */
    VERIFIER(!strcmp(un->drone, k == 5 || k == 34 ? "etherfpv.base/whoop-65-1s" : ""));
  }
  VERIFIER(!strcmp(v.contents[34].id, "etherfpv.base/maison"));

  VERIFIER(!strcmp(v.contents[4].id, "etherfpv.base/bando"));
  VERIFIER(!strcmp(v.contents[28].id, "etherfpv.base/mars") && !strcmp(v.contents[28].kind, "world"));
  VERIFIER(!strcmp(v.contents[4].looks[0], "overcast") && !strcmp(v.contents[4].looks[1], "evening") && !strcmp(v.contents[4].looks[2], "night"));

  VERIFIER(api->create(NULL, &s) == DS_OK);
  VERIFIER(api->choose_vehicle(NULL, 0, c, "5inch-6s") == DS_ERROR_ARGUMENT);
  VERIFIER(api->choose_vehicle(s, 1, c, "5inch-6s") == DS_ERROR_ARGUMENT);
  VERIFIER(api->choose_vehicle(s, 0, NULL, "5inch-6s") == DS_ERROR_ARGUMENT);
  VERIFIER(api->choose_vehicle(s, 0, c, NULL) == DS_ERROR_ARGUMENT);
  VERIFIER(api->get_vehicle(s, 0, &court) == DS_ERROR_STATE);
  VERIFIER(api->choose_vehicle(s, 0, c, "whoop-65-1s") == DS_OK && api->get_vehicle(s, 0, &court) == DS_OK);
  /* Un autre drone entre les deux, pour que le second choix compte. */
  VERIFIER(api->choose_vehicle(s, 0, c, "5inch-6s") == DS_OK && api->get_vehicle(s, 0, &complet) == DS_OK);
  VERIFIER(memcmp(&court, &complet, sizeof court));
  VERIFIER(api->choose_vehicle(s, 0, c, "etherfpv.base/whoop-65-1s") == DS_OK);
  VERIFIER(api->get_vehicle(s, 0, &complet) == DS_OK && !memcmp(&court, &complet, sizeof court));
  char enorme[100001];
  memset(enorme, 'a', sizeof enorme - 1);
  enorme[sizeof enorme - 1] = 0;
  const char *refus[][2] = {{"absent", "etherfpv.base/absent"}, {"../x", "../x"}, {"", "Identifiant"},
                            {"autre.extension/5inch-6s", "autre.extension/5inch-6s"},
                            {"\xff", "Identifiant"}, {enorme, "trop long"}};
  for (size_t k = 0; k < sizeof refus / sizeof *refus; k++) {
    refuse_drone(c, refus[k][0], refus[k][1]);
    refuse_carte(c, refus[k][0], refus[k][1]);
  }
  /* Le bon nom, mais pas le bon genre. */
  refuse_drone(c, "anneau-10", "etherfpv.base/anneau-10");
  refuse_carte(c, "5inch-6s", "etherfpv.base/5inch-6s");
  VERIFIER(api->open_map(NULL, "bando", &p, erreur, sizeof erreur) == DS_ERROR_ARGUMENT && !p);
  VERIFIER(api->open_map(c, NULL, &p, erreur, sizeof erreur) == DS_ERROR_ARGUMENT && !p);
  VERIFIER(api->open_map(c, "bando", NULL, erreur, sizeof erreur) == DS_ERROR_ARGUMENT);

  /* Carte ouverte sur un autre fil pendant que la session choisit son drone. */
  pthread_t fil;
  VERIFIER(!pthread_create(&fil, NULL, ouvrir_anneau, c));
  for (int k = 0; k < 20; k++) VERIFIER(api->choose_vehicle(s, 0, c, "whoop-65-1s") == DS_OK);
  VERIFIER(!pthread_join(fil, (void **)&p) && p);
  /* Catalogue rendu : la carte et le drone servent encore. */
  VERIFIER(api->close_catalog(c) == DS_OK && api->close_catalog(NULL) == DS_OK);
  VERIFIER(api->package_view(p, &carte) == DS_OK);
  VERIFIER(!strcmp(carte.content_id, "etherfpv.base/anneau-10") && !strcmp(carte.version, "1.0.0"));
  VERIFIER(carte.map.pass_count == 10);
  VERIFIER(api->get_vehicle(s, 0, &complet) == DS_OK && !memcmp(&court, &complet, sizeof court));
  uint32_t demande;
  VERIFIER(api->load_map(s, carte.dscol, carte.dscol_len, carte.course, carte.course_len, carte.map_hash,
                         &demande) == DS_OK);
  VERIFIER(api->close_package(p) == DS_OK); /* pendant le chargement : `load_map` a copié */
  for (vus = 0; !VU(DS_EVENT_REQUEST_DONE); dormir(0.01)) {
    evenements();
    VERIFIER(!VU(DS_EVENT_REQUEST_FAILED));
  }
  /* Les réglages du catalogue ne suivent pas un drone donné par sa fiche. */
  VERIFIER(api->set_vehicle(s, 0, (const uint8_t *)toml, n) == DS_OK);
  VERIFIER(api->start(s, "/absent.elf", NULL, "/tmp", 1) == DS_ERROR_ARGUMENT);
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
}

static void refuse_meteo(int32_t code, int32_t attendu, const char *mot) {
  DsWeather w;
  char m[512];
  VERIFIER(code == attendu);
  api->last_error(s, m, sizeof m);
  VERIFIER(strstr(m, mot));
  VERIFIER(api->get_weather(s, &w) == DS_OK && w.seed == 77 && proche(w.wind_mps, 4.5)); /* la précédente reste */
}

/* Météo choisie avant le départ. */
/* Carte du catalogue, avec ses murs. */
static void decor(const DsCatalog *c, const char *id) {
  DsPackage *p;
  DsPackageView v;
  uint32_t demande;
  VERIFIER(api->open_map(c, id, &p, NULL, 0) == DS_OK && api->package_view(p, &v) == DS_OK);
  VERIFIER(api->load_map(s, v.dscol, v.dscol_len, v.course, v.course_len, v.map_hash, &demande) == DS_OK);
  VERIFIER(api->close_package(p) == DS_OK);
  for (vus = 0; !VU(DS_EVENT_REQUEST_DONE); dormir(0.01)) {
    evenements();
    VERIFIER(!VU(DS_EVENT_REQUEST_FAILED));
  }
}

/* Il ne pleut pas à l'intérieur : le toit de la pièce est au-dessus du départ. */
static void toits(const DsCatalog *c) {
  DsPackage *p;
  DsPackageView v;
  float haut[9];
  VERIFIER(api->open_map(c, "piece", &p, NULL, 0) == DS_OK && api->package_view(p, &v) == DS_OK);
  const double coin[2] = {v.map.start_m[0] - 0.5, v.map.start_m[1] - 0.5}, loin[2] = {1e5, 1e5};
  const uint32_t n[2] = {3, 3}, trop[2] = {2001, 2000};
  VERIFIER(api->package_roofs(p, coin, 0.5, n, haut) == DS_OK && haut[4] > v.map.start_m[2] + 1);
  VERIFIER(api->package_roofs(p, loin, 0.5, n, haut) == DS_OK && haut[4] < -1e30);
  VERIFIER(api->package_roofs(NULL, coin, 0.5, n, haut) == DS_ERROR_ARGUMENT);
  VERIFIER(api->package_roofs(p, coin, 0, n, haut) == DS_ERROR_ARGUMENT);
  VERIFIER(api->package_roofs(p, coin, 0.5, trop, haut) == DS_ERROR_ARGUMENT);
  VERIFIER(api->package_roofs(p, coin, 0.5, n, NULL) == DS_ERROR_ARGUMENT);
  VERIFIER(api->close_package(p) == DS_OK);
}

static void meteo(const char *base) {
  static const char TOML[] = "schema = 1\nid = \"vent\"\nseed = 5\nmode = \"fixed\"\nturbulence_height_m = 3.0\n"
      "sun = { elevation_deg = 20.0, azimuth_deg = 90.0 }\n[[step]]\nt_s = 0.0\nwind_mps = 2.0\nwind_from_deg = 90.0\n"
      "gust_mps = 2.0\ngust_interval_s = 20.0\ngust_length_m = 40.0\nturbulence = 0.0\nroughness_m = 0.03\n"
      "visibility_m = 900.0\ncloud_cover = 0.5\n";
  const uint64_t graine = 77;
  DsCatalog *c;
  DsWeather w;
  double p[3] = {0, 0, 2};
  VERIFIER(api->open_catalog(base, &c, NULL, 0) == DS_OK && api->create(NULL, &s) == DS_OK);
  VERIFIER(api->get_weather(s, &w) == DS_ERROR_STATE && api->get_weather(NULL, &w) == DS_ERROR_ARGUMENT);
  toits(c);
  VERIFIER(api->load_weather(s, c, "hiver", NULL, 0) == DS_OK && api->get_weather(s, &w) == DS_OK);
  VERIFIER(w.seed == 48213 && proche(w.wind_mps, 3) && proche(w.wind_from_deg, 240) && proche(w.gust_mps, 5));
  VERIFIER(w.rho > 1.30 && w.rho < 1.33 && w.sound_speed > 327 && w.sound_speed < 330 && proche(w.visibility_m, 20000));
  VERIFIER(api->load_weather(s, c, "etherfpv.base/venteux", &graine, 0.25) == DS_OK);
  VERIFIER(api->get_weather(s, &w) == DS_OK && proche(w.shelter, 0.25) && proche(w.gust_mps, 6.75));
  refuse_meteo(api->load_weather(s, c, "absent", NULL, 0), DS_ERROR_FAILED, "etherfpv.base/absent");
  refuse_meteo(api->load_weather(s, c, "bando", NULL, 0), DS_ERROR_FAILED, "etherfpv.base/bando");
  refuse_meteo(api->load_weather(s, c, "brise", NULL, 2), DS_ERROR_FAILED, "shelter");
  refuse_meteo(api->load_weather(s, c, "brise", NULL, __builtin_nan("")), DS_ERROR_FAILED, "shelter");
  refuse_meteo(api->load_weather(s, NULL, "brise", NULL, 0), DS_ERROR_ARGUMENT, "Catalogue");
  refuse_meteo(api->load_weather(s, c, NULL, NULL, 0), DS_ERROR_ARGUMENT, "Identifiant");
  refuse_meteo(api->set_weather(s, (const uint8_t *)TOML, 40, NULL, 0), DS_ERROR_FAILED, "");
  refuse_meteo(api->get_weather(s, NULL), DS_ERROR_ARGUMENT, "Destination");
  refuse_meteo(api->sample_wind(s, p, 1, 0, p), DS_ERROR_STATE, "pas commencé");
  VERIFIER(api->set_weather(s, (const uint8_t *)TOML, sizeof TOML - 1, NULL, 0) == DS_OK);
  VERIFIER(api->get_weather(s, &w) == DS_OK && w.seed == 5 && proche(w.visibility_m, 900) && proche(w.cloud_cover, 0.5));
  VERIFIER(proche(w.rho, 1.225) && w.has_sun == 1 && w.has_cloud_cover == 1 && proche(w.sun_azimuth_deg, 90));
  /* Les météos du jeu laissent soleil et nuages à la carte. */
  VERIFIER(api->load_weather(s, c, "venteux", NULL, 0) == DS_OK && api->get_weather(s, &w) == DS_OK);
  VERIFIER(w.has_sun == 0 && w.has_cloud_cover == 0 && w.precipitation == DS_PRECIPITATION_NONE && w.precipitation_mm_h == 0);
  VERIFIER(api->load_weather(s, c, "neige", NULL, 0) == DS_OK && api->get_weather(s, &w) == DS_OK);
  VERIFIER(w.precipitation == DS_PRECIPITATION_SNOW && proche(w.precipitation_mm_h, 1));
  VERIFIER(api->load_weather(s, c, "averse", NULL, 1) == DS_OK && api->get_weather(s, &w) == DS_OK);
  VERIFIER(w.precipitation == DS_PRECIPITATION_RAIN && proche(w.precipitation_mm_h, 20));
  /* Le milieu donné ensuite retire la météo ; donné avant, il garde son air. */
  DsEnvironment mars = {3.71, 0.02, 240.0, 1.0, 1.0, {0, 0, 0}};
  VERIFIER(api->set_environment(s, &mars) == DS_OK && api->get_weather(s, &w) == DS_ERROR_STATE);
  VERIFIER(api->load_weather(s, c, "hiver", NULL, 0) == DS_OK && api->get_weather(s, &w) == DS_OK && proche(w.rho, 0.02));
  /* Pas d'eau qui tombe sur Mars. */
  VERIFIER(api->load_weather(s, c, "pluie", NULL, 0) == DS_OK && api->get_weather(s, &w) == DS_OK);
  VERIFIER(w.precipitation == DS_PRECIPITATION_NONE && w.precipitation_mm_h == 0);
  VERIFIER(api->set_weather(s, NULL, 0, NULL, 0) == DS_OK && api->get_weather(s, &w) == DS_ERROR_STATE);
  /* Les murs de la carte abritent à la place de l'abri demandé, une fois le vent calculé. */
  VERIFIER(api->load_weather(s, c, "venteux", NULL, 1) == DS_OK && api->get_weather(s, &w) == DS_OK);
  VERIFIER(w.obstacles == DS_OBSTACLES_IGNORED && w.shelter == 1 && w.wind_mps == 0);
  decor(c, "bando");
  for (double debut = maintenant(); w.obstacles != DS_OBSTACLES_FELT; dormir(0.01), evenements())
    VERIFIER(maintenant() - debut < 60 && api->get_weather(s, &w) == DS_OK);
  VERIFIER(w.shelter == 0 && proche(w.wind_mps, 6));
  VERIFIER(api->close_catalog(c) == DS_OK && api->destroy(s) == DS_OK);
  s = NULL;
}

static void refuse_mode(int32_t code, int32_t attendu, const char *mot) {
  char m[512];
  VERIFIER(code == attendu);
  api->last_error(s, m, sizeof m);
  VERIFIER(strstr(m, mot));
}

static void charger(const char *parcours) {
  uint32_t demande;
  VERIFIER(api->load_map(s, NULL, 0, (const uint8_t *)parcours, strlen(parcours), NULL, &demande) == DS_OK);
  for (vus = 0; !VU(DS_EVENT_REQUEST_DONE); dormir(0.01)) {
    evenements();
    VERIFIER(!VU(DS_EVENT_REQUEST_FAILED));
  }
}

/* Mode choisi après le décor, avant le départ. */
static void modes(const char *base) {
  DsCatalog *c;
  DsGameState g;
  char raisons[256];
  VERIFIER(api->open_catalog(base, &c, NULL, 0) == DS_OK && api->create(NULL, &s) == DS_OK);
  refuse_mode(api->load_mode(s, c, "vol-libre"), DS_ERROR_STATE, "décor");
  charger("");
  VERIFIER(api->load_mode(s, c, "vol-libre") == DS_OK);
  refuse_mode(api->load_mode(s, c, "contre-la-montre"), DS_ERROR_FAILED, "parcours");
  charger(UN_PASSAGE);
  refuse_mode(api->load_mode(s, c, "contre-la-montre"), DS_ERROR_FAILED, "un seul passage");
  VERIFIER(api->load_mode(s, c, "vol-libre") == DS_OK);
  charger(PARCOURS);
  VERIFIER(api->load_mode(s, c, "etherfpv.base/contre-la-montre") == DS_OK);
  refuse_mode(api->load_mode(s, c, "absent"), DS_ERROR_FAILED, "etherfpv.base/absent");
  refuse_mode(api->load_mode(s, c, "bando"), DS_ERROR_FAILED, "etherfpv.base/bando");
  refuse_mode(api->load_mode(s, NULL, "vol-libre"), DS_ERROR_ARGUMENT, "Catalogue");
  refuse_mode(api->load_mode(s, c, NULL), DS_ERROR_ARGUMENT, "Identifiant");
  refuse_mode(api->get_game_state(s, 0, &g), DS_ERROR_STATE, "pas commencé");
  refuse_mode(api->game_command(s, DS_COMMAND_RESTART), DS_ERROR_STATE, "pas commencé");
  refuse_mode(api->game_command(s, 2), DS_ERROR_ARGUMENT, "inconnue");
  refuse_mode(api->open_profile(s, NULL, "essai"), DS_ERROR_ARGUMENT, "Chemin");
  refuse_mode(api->open_profile(s, "", "essai"), DS_ERROR_ARGUMENT, "Chemin");
  refuse_mode(api->open_profile(s, "/tmp", NULL), DS_ERROR_ARGUMENT, "Profil");
  refuse_mode(api->open_profile(s, "/tmp", "../ailleurs"), DS_ERROR_FAILED, "ailleurs");
  refuse_mode(api->note_view(s, NULL, "evening"), DS_ERROR_ARGUMENT, "Style");
  refuse_mode(api->note_view(s, "manga", "un soir"), DS_ERROR_FAILED, "un soir");
  VERIFIER(api->unranked_reasons(0, raisons, sizeof raisons) == 0 && !raisons[0]);
  api->unranked_reasons(DS_UNRANKED_DAMAGE | DS_UNRANKED_WEATHER | DS_UNRANKED_PHYSICS, raisons, sizeof raisons);
  VERIFIER(!strcmp(raisons, "dégâts activés ; météo ; drone modifié ou non livré avec le jeu"));
  VERIFIER(api->close_catalog(c) == DS_OK && api->destroy(s) == DS_OK);
  s = NULL;
}

static void refuse_info(const DsCatalog *c, const char *id, DsModeInfo *out, int32_t attendu, const char *mot) {
  char m[512] = "";
  VERIFIER(api->mode_info(c, id, out, m, sizeof m) == attendu && strstr(m, mot));
}

static void refuse_progres(const DsCatalog *c, const char *racine, const char *lecon, uint32_t appareil,
                           int32_t attendu, const char *mot) {
  DsProgress p;
  char m[512] = "";
  VERIFIER(api->progress_get(c, racine, "essai", lecon, appareil, &p, m, sizeof m) == attendu && strstr(m, mot));
}

/* Leçons : lues sans vol, choisies seulement avec leur carte et leur drone. */
static void lecons(const char *base) {
  char racine[] = "/tmp/essai-lecons-XXXXXX", id[16], m[512] = "?";
  DsCatalog *c;
  DsModeInfo i;
  DsLessonZone z;
  DsProgress p;
  DsText t;
  DsPackage *q;
  DsPackageView v;
  uint32_t demande;
  VERIFIER(mkdtemp(racine) && api->open_catalog(base, &c, NULL, 0) == DS_OK && api->create(NULL, &s) == DS_OK);
  VERIFIER(api->mode_info(c, "vol-libre", &i, m, sizeof m) == DS_OK && i.kind == DS_MODE_FREE && !m[0]);
  VERIFIER(!i.needed && !i.text.fr[0] && !i.map[0]);
  VERIFIER(api->mode_info(c, "contre-la-montre", &i, NULL, 0) == DS_OK && i.kind == DS_MODE_RACE);
  for (uint32_t k = 1; k <= 5; k++) {
    snprintf(id, sizeof id, "lecon-%u", k);
    VERIFIER(api->mode_info(c, id, &i, NULL, 0) == DS_OK && i.kind == DS_MODE_LESSON);
    VERIFIER(i.flight_mode == (k < 4 ? DS_WANTED_ANGLE : DS_WANTED_ACRO));
    VERIFIER(i.needed && i.needed <= i.last && i.text.fr[0] && i.text.en[0]);
    VERIFIER(!strcmp((char *)i.map, "etherfpv.base/terrain-ecole") && !strcmp((char *)i.weather, "etherfpv.base/calme"));
    VERIFIER(!strcmp((char *)i.drone, "etherfpv.base/5inch-6s") && !i.prerequisite[0] == (k == 1));
    VERIFIER(api->progress_get(c, racine, "essai", id, DS_DEVICE_RADIO, &p, m, sizeof m) == DS_OK && !m[0]);
    VERIFIER(!p.successes && !p.tries && !p.total && !p.done && !p.done_unix_s);
  }
  VERIFIER(!strcmp((char *)i.prerequisite, "etherfpv.base/lecon-4"));
  VERIFIER(rmdir(racine) == 0); /* lire n'a rien créé */
  refuse_info(c, "absent", &i, DS_ERROR_FAILED, "etherfpv.base/absent");
  refuse_info(c, "bando", &i, DS_ERROR_FAILED, "etherfpv.base/bando");
  refuse_info(NULL, "lecon-1", &i, DS_ERROR_ARGUMENT, "Catalogue");
  refuse_info(c, "lecon-1", NULL, DS_ERROR_ARGUMENT, "Destination");
  refuse_progres(c, racine, "vol-libre", DS_DEVICE_RADIO, DS_ERROR_FAILED, "etherfpv.base/vol-libre");
  refuse_progres(c, racine, "lecon-1", 9, DS_ERROR_ARGUMENT, "Appareil");
  refuse_progres(c, "", "lecon-1", DS_DEVICE_GAMEPAD, DS_ERROR_ARGUMENT, "Chemin");
  refuse_progres(c, "/dev/null", "lecon-1", DS_DEVICE_GAMEPAD, DS_ERROR_FAILED, "/dev/null");
  charger(PARCOURS);
  refuse_mode(api->load_mode(s, c, "lecon-1"), DS_ERROR_LESSON, "etherfpv.base/terrain-ecole");
  VERIFIER(api->open_map(c, "terrain-ecole", &q, NULL, 0) == DS_OK && api->package_view(q, &v) == DS_OK);
  VERIFIER(api->load_map(s, v.dscol, v.dscol_len, v.course, v.course_len, v.map_hash, &demande) == DS_OK);
  for (vus = 0; !VU(DS_EVENT_REQUEST_DONE); dormir(0.01)) {
    evenements();
    VERIFIER(!VU(DS_EVENT_REQUEST_FAILED));
  }
  VERIFIER(api->load_mode(s, c, "lecon-1") == DS_OK);
  refuse_mode(api->get_game_text(s, DS_TEXT_STEP, &t), DS_ERROR_STATE, "pas commencé");
  refuse_mode(api->get_lesson_zone(s, &z), DS_ERROR_STATE, "pas commencé");
  refuse_mode(api->get_lesson_person(s, &z), DS_ERROR_STATE, "pas commencé");
  refuse_mode(api->get_game_text(s, 2, &t), DS_ERROR_ARGUMENT, "inconnu");
  VERIFIER(api->choose_vehicle(s, 0, c, "whoop-65-1s") == DS_OK);
  refuse_mode(api->start(s, "/absent.elf", NULL, "/tmp", 1), DS_ERROR_LESSON, "etherfpv.base/5inch-6s");
  VERIFIER(api->close_package(q) == DS_OK && api->close_catalog(c) == DS_OK && api->destroy(s) == DS_OK);
}

static void charger_du_catalogue(const DsCatalog *c, const char *id) {
  DsPackage *p;
  DsPackageView carte;
  uint32_t demande;
  VERIFIER(api->open_map(c, id, &p, NULL, 0) == DS_OK && api->package_view(p, &carte) == DS_OK);
  VERIFIER(api->load_map(s, carte.dscol, carte.dscol_len, carte.course, carte.course_len, carte.map_hash,
                         &demande) == DS_OK && api->close_package(p) == DS_OK);
  for (vus = 0; !VU(DS_EVENT_REQUEST_DONE); dormir(0.01)) evenements();
}

/* Départ refusé à cause de la taille du drone. Sans ses réglages, il est refusé de toute façon. */
static int trop_grand(void) {
  char texte[256];
  VERIFIER(api->start(s, "/absent", "/absent", "/tmp/inutile", 1) != DS_OK);
  api->last_error(s, texte, sizeof texte);
  return strstr(texte, "trop grand") != NULL;
}

/* Adversaires choisis avant le départ : tout refus arrive ici, avec sa raison. */
static void adversaires(const char *base) {
  DsCatalog *c;
  DsRace course;
  char fichier[512]; /* n'importe quel fichier : rien n'est lancé ici */
  snprintf(fichier, sizeof fichier, "%s/extension.toml", base);
  DsOpponent un = {fichier, base, "anneau-10", "/tmp/inutile", 1, DS_LEVEL_GOOD, 0};
  VERIFIER(api->open_catalog(base, &c, NULL, 0) == DS_OK && api->create(NULL, &s) == DS_OK);
  /* Dit avant le vol, sans charger la carte : seulement là où un tracé est livré. */
  uint32_t vole = 9;
  VERIFIER(api->rivals_fly(c, "anneau-10", "5inch-6s", &vole) == DS_OK && vole == 1);
  VERIFIER(api->rivals_fly(c, "bando", "5inch-6s", &vole) == DS_OK && vole == 1);
  VERIFIER(api->rivals_fly(c, "bando", "reference-5inch-6s", &vole) == DS_OK && vole == 0);
  /* Un drone composé : personne n'a tracé sa course. */
  VERIFIER(api->rivals_fly(c, "anneau-10", "local/compose", &vole) == DS_OK && vole == 0);
  VERIFIER(api->rivals_fly(c, "piece", "5inch-6s", &vole) == DS_OK && vole == 0);
  VERIFIER(api->rivals_fly(c, "essai.autre/bando", "5inch-6s", &vole) == DS_OK && vole == 0);
  VERIFIER(api->rivals_fly(c, "bando", NULL, &vole) == DS_ERROR_ARGUMENT && api->rivals_fly(c, "bando", "5inch-6s", NULL) == DS_ERROR_ARGUMENT);
  VERIFIER(api->choose_vehicle(s, 0, c, "5inch-6s") == DS_OK);
  charger_du_catalogue(c, "anneau-10");
  refuse_mode(api->add_opponent(s, c, &un), DS_ERROR_STATE, "avant les adversaires");
  VERIFIER(api->load_mode(s, c, "contre-la-montre") == DS_OK);
  refuse_mode(api->add_opponent(s, c, &un), DS_ERROR_STATE, "avant les adversaires");
  VERIFIER(api->load_mode(s, c, "course-ordinateur") == DS_OK);
  refuse_mode(api->start(s, "/absent", NULL, "/tmp/inutile", 1), DS_ERROR_STATE, "Aucun adversaire");
  refuse_mode(api->add_opponent(s, c, NULL), DS_ERROR_ARGUMENT, "manquant");
  DsOpponent faux = un;
  faux.level = 3;
  refuse_mode(api->add_opponent(s, c, &faux), DS_ERROR_ARGUMENT, "Niveau");
  faux = un, faux.program = "/absent";
  refuse_mode(api->add_opponent(s, c, &faux), DS_ERROR_RACE_PROGRAM, "/absent");
  faux = un, faux.map = "bando";
  refuse_mode(api->add_opponent(s, c, &faux), DS_ERROR_ARGUMENT, "autre carte");
  for (int k = 0; k < 3; k++) VERIFIER(api->add_opponent(s, c, &un) == DS_OK);
  refuse_mode(api->add_opponent(s, c, &un), DS_ERROR_ARGUMENT, "Trois");
  refuse_mode(api->get_race(s, 0, &course), DS_ERROR_STATE, "Aucune course");
  /* Une météo que les adversaires ne peuvent pas relire : refusée, jamais remplacée par un air calme. */
  const char *vent = "schema = 1\nid = \"x\"\nseed = 1\nmode = \"fixed\"\nturbulence_height_m = 3.0\n[[step]]\nt_s = 0.0\n"
                     "wind_mps = 3.0\nwind_from_deg = 0.0\ngust_mps = 5.0\ngust_interval_s = 20.0\ngust_length_m = 40.0\n"
                     "turbulence = 1.0\nroughness_m = 0.03\nvisibility_m = 20000.0\n";
  VERIFIER(api->set_weather(s, (const uint8_t *)vent, strlen(vent), NULL, 0) == DS_OK);
  refuse_mode(api->start(s, "/absent", NULL, "/tmp/inutile", 1), DS_ERROR_RACE_WEATHER, "météo du jeu");
  VERIFIER(api->set_weather(s, NULL, 0, NULL, 0) == DS_OK);
  /* Un autre drone, sans tracé : les adversaires choisis ne valent plus rien. */
  VERIFIER(api->choose_vehicle(s, 0, c, "whoop-65-1s") == DS_OK);
  refuse_mode(api->add_opponent(s, c, &un), DS_ERROR_RACE_CONTENT, "aucun tracé");
  refuse_mode(api->start(s, "/absent", NULL, "/tmp/inutile", 1), DS_ERROR_STATE, "Aucun adversaire");
  /* Dans la maison, un grand drone vole mais ne court pas, même choisi après le mode. */
  const char *courses[] = {"contre-la-montre", "course-ordinateur", "vol-libre"};
  charger_du_catalogue(c, "maison");
  for (int k = 0; k < 3; k++) {
    VERIFIER(api->choose_vehicle(s, 0, c, "whoop-65-1s") == DS_OK && api->load_mode(s, c, courses[k]) == DS_OK);
    VERIFIER(!trop_grand());
    VERIFIER(api->choose_vehicle(s, 0, c, "5inch-6s") == DS_OK && trop_grand() == (k < 2));
  }
  charger_du_catalogue(c, "bando");
  VERIFIER(api->load_mode(s, c, "contre-la-montre") == DS_OK && !trop_grand());
  VERIFIER(api->close_catalog(c) == DS_OK && api->destroy(s) == DS_OK);
  s = NULL;
}

/* Duel choisi avant le départ : sur sa carte, contre un seul adversaire, sans météo. */
static void duel_choisi(const char *base) {
  DsCatalog *c;
  DsDuel d;
  DsVehicle v;
  DsModeInfo i;
  char fichier[512]; /* rien n'est lancé ici */
  snprintf(fichier, sizeof fichier, "%s/extension.toml", base);
  DsOpponent un = {fichier, base, "arene-duel", "/tmp/inutile", 1, DS_LEVEL_GOOD, DS_CONE_EXPERT};
  VERIFIER(api->open_catalog(base, &c, NULL, 0) == DS_OK && api->create(NULL, &s) == DS_OK);
  VERIFIER(api->mode_info(c, "duel-ordinateur", &i, NULL, 0) == DS_OK && i.kind == DS_MODE_DUEL);
  VERIFIER(strcmp((const char *)i.map, "etherfpv.base/arene-duel") == 0);
  VERIFIER(api->choose_vehicle(s, 0, c, "whoop-65-1s") == DS_OK);
  charger_du_catalogue(c, "anneau-10");
  refuse_mode(api->load_mode(s, c, "duel-ordinateur"), DS_ERROR_FAILED, "etherfpv.base/arene-duel");
  charger_du_catalogue(c, "arene-duel");
  VERIFIER(api->get_vehicle(s, 0, &v) == DS_OK);
  const double fiche = v.camera_tilt_rad;
  VERIFIER(api->load_mode(s, c, "duel-ordinateur") == DS_OK);
  /* L'image et l'arbitre visent au même angle. */
  VERIFIER(api->get_vehicle(s, 0, &v) == DS_OK && v.camera_tilt_rad > 0.1745 && v.camera_tilt_rad < 0.1746);
  VERIFIER(fiche < 0.17 || fiche > 0.18);
  refuse_mode(api->start(s, "/absent", NULL, "/tmp/inutile", 1), DS_ERROR_STATE, "Aucun adversaire");
  DsOpponent faux = un;
  faux.cone = 3;
  refuse_mode(api->add_opponent(s, c, &faux), DS_ERROR_ARGUMENT, "Cône");
  faux = un, faux.level = 3;
  refuse_mode(api->add_opponent(s, c, &faux), DS_ERROR_ARGUMENT, "Niveau");
  /* Aucun tracé de l'arène, et c'est normal. */
  VERIFIER(api->add_opponent(s, c, &un) == DS_OK);
  refuse_mode(api->add_opponent(s, c, &un), DS_ERROR_ARGUMENT, "Un seul");
  refuse_mode(api->get_duel(s, 0, &d), DS_ERROR_STATE, "");
  VERIFIER(api->load_weather(s, c, "brise", NULL, 0) == DS_OK);
  refuse_mode(api->start(s, "/absent", NULL, "/tmp/inutile", 1), DS_ERROR_STATE, "sans météo");
  /* Un autre mode retire l'adversaire et rend sa caméra au drone. */
  VERIFIER(api->load_mode(s, c, "vol-libre") == DS_OK);
  VERIFIER(api->get_vehicle(s, 0, &v) == DS_OK && v.camera_tilt_rad == fiche);
  refuse_mode(api->add_opponent(s, c, &un), DS_ERROR_STATE, "avant les adversaires");
  VERIFIER(api->close_catalog(c) == DS_OK && api->destroy(s) == DS_OK);
  s = NULL;
}

/* Records lus sans session. */
static uint32_t records(DsCatalog *c, const char *racine, const DsRecordQuery *q, DsRecord r[4]) {
  char m[512] = "?";
  uint32_t n = 9;
  int32_t code = api->records_get(c, racine, "essai", q, r, &n, m, sizeof m);
  if (code || m[0]) fprintf(stderr, "records_get : %s\n", m);
  VERIFIER(code == DS_OK && !m[0]);
  return n;
}

static void refuse_records(const DsCatalog *c, const char *racine, const DsRecordQuery *q, int32_t attendu,
                           const char *mot) {
  DsRecord r[4];
  char m[512] = "";
  uint32_t n = 9;
  VERIFIER(api->records_get(c, racine, "essai", q, r, &n, m, sizeof m) == attendu && n == 0 && strstr(m, mot));
}

/* Rend `other_map`. */
static uint32_t autre_carte(DsCatalog *c, const char *racine, const DsRecordQuery *q) {
  DsOutlook o = {9, 9, 9};
  char m[512] = "?";
  VERIFIER(api->outlook(c, racine, "essai", q, &o, m, sizeof m) == DS_OK && !m[0] && o.obstacles == DS_OBSTACLES_IGNORED && !o.too_big);
  return o.other_map;
}

static const DsRecordQuery ALLER_RETOUR = {
    .mode = "contre-la-montre", .map = "anneau-10", .drone = "5inch-6s", .weather = "calme"};

static void records_absents(const char *base) {
  char racine[] = "/tmp/essai-profil-XXXXXX";
  DsCatalog *c;
  DsRecord r[4];
  uint32_t n;
  VERIFIER(mkdtemp(racine) && api->open_catalog(base, &c, NULL, 0) == DS_OK);
  DsRecordQuery q = ALLER_RETOUR;
  VERIFIER(records(c, racine, &q, r) == 0);
  VERIFIER(rmdir(racine) == 0); /* lire n'a rien créé */
  VERIFIER(records(c, racine, &q, r) == 0 && access(racine, F_OK) != 0);
  refuse_records(NULL, racine, &q, DS_ERROR_ARGUMENT, "Catalogue");
  refuse_records(c, NULL, &q, DS_ERROR_ARGUMENT, "Chemin");
  refuse_records(c, "", &q, DS_ERROR_ARGUMENT, "Chemin");
  refuse_records(c, "/dev/null", &q, DS_ERROR_FAILED, "/dev/null");
  refuse_records(c, racine, NULL, DS_ERROR_ARGUMENT, "Question");
  VERIFIER(api->records_get(c, racine, "essai", &q, NULL, &n, NULL, 0) == DS_ERROR_ARGUMENT);
  VERIFIER(api->records_get(c, racine, "essai", &q, r, NULL, NULL, 0) == DS_ERROR_ARGUMENT);
  /* Le vent de la carte, sans profil ; aucun dossier créé. */
  DsOutlook o;
  q.map = "bando", q.weather = "venteux";
  VERIFIER(api->outlook(c, NULL, NULL, &q, &o, NULL, 0) == DS_OK && o.obstacles == DS_OBSTACLES_FELT && !o.other_map);
  q.map = "maison", q.weather = "calme";
  VERIFIER(api->outlook(c, NULL, NULL, &q, &o, NULL, 0) == DS_OK && o.too_big == 1);
  q.map = "absente";
  VERIFIER(api->outlook(c, NULL, NULL, &q, &o, NULL, 0) == DS_ERROR_FAILED);
  q = ALLER_RETOUR;
  VERIFIER(autre_carte(c, racine, &q) == 0 && access(racine, F_OK) != 0);
  VERIFIER(api->outlook(c, racine, NULL, &q, &o, NULL, 0) == DS_ERROR_ARGUMENT);
  VERIFIER(api->outlook(c, NULL, NULL, &q, NULL, NULL, 0) == DS_ERROR_ARGUMENT);
  q.map = "absente";
  refuse_records(c, racine, &q, DS_ERROR_FAILED, "etherfpv.base/absente");
  q = ALLER_RETOUR, q.damage = 3;
  refuse_records(c, racine, &q, DS_ERROR_ARGUMENT, "dégâts");
  q = ALLER_RETOUR, q.weather = "brise", q.shelter = 2;
  refuse_records(c, racine, &q, DS_ERROR_FAILED, "shelter");
  q = ALLER_RETOUR, q.world = "titan";
  VERIFIER(records(c, racine, &q, r) == 0);
  q.world = "mars";
  refuse_records(c, racine, &q, DS_ERROR_FAILED, "etherfpv.base/mars-5kg");
  q.world = "absent";
  refuse_records(c, racine, &q, DS_ERROR_FAILED, "etherfpv.base/absent");
  VERIFIER(api->close_catalog(c) == DS_OK);
}

static void refuse_monde(int32_t code, int32_t attendu, const char *mot) {
  char m[512];
  api->last_error(s, m, sizeof m);
  if (code != attendu || !strstr(m, mot)) fprintf(stderr, "code %d : %s\n", code, m), exit(1);
}

/* Le monde choisi impose son drone, son air et ses limites, dans tous les ordres. */
static void mondes(const char *base) {
  DsCatalog *c;
  DsWorld w;
  DsVehicle v;
  VERIFIER(api->open_catalog(base, &c, NULL, 0) == DS_OK && api->create(NULL, &s) == DS_OK);
  refuse_monde(api->get_world(s, &w), DS_ERROR_STATE, "Terre");
  VERIFIER(api->load_world(s, NULL, NULL) == DS_OK);
  refuse_monde(api->choose_vehicle(s, 0, c, "mars-5kg"), DS_ERROR_AIR, "0.017");
  refuse_monde(api->load_world(s, c, "absent"), DS_ERROR_FAILED, "etherfpv.base/absent");
  refuse_monde(api->load_world(s, c, "calme"), DS_ERROR_FAILED, "etherfpv.base/calme");
  refuse_monde(api->load_world(s, NULL, "mars"), DS_ERROR_ARGUMENT, "Catalogue");
  VERIFIER(api->get_vehicle(s, 0, &v) == DS_ERROR_STATE); /* aucun refus n'a rien choisi */

  VERIFIER(api->load_world(s, c, "mars") == DS_OK && api->get_world(s, &w) == DS_OK);
  VERIFIER(!strcmp((char *)w.drone, "etherfpv.base/mars-5kg") && w.wind_max_mps == 14 && w.rho < 0.02);
  VERIFIER(strstr((char *)w.about_fr, "14 m/s au plus") && strstr((char *)w.about_en, "14 m/s at most"));
  /* L'averse passe : son vent souffle, mais aucune eau ne tombe hors de la Terre. */
  DsWeather averse;
  VERIFIER(api->load_weather(s, c, "averse", NULL, 0) == DS_OK && api->get_weather(s, &averse) == DS_OK);
  VERIFIER(proche(averse.gust_mps, 10) && averse.precipitation == DS_PRECIPITATION_NONE && averse.precipitation_mm_h == 0);
  VERIFIER(api->load_weather(s, c, "rafales", NULL, 0) == DS_OK);

  /* La météo d'abord : le monde est refusé, et le précédent reste. */
  refuse_monde(api->load_world(s, c, "titan"), DS_ERROR_WIND, "Titan");
  VERIFIER(api->get_world(s, &w) == DS_OK && w.wind_max_mps == 14);
  /* Le monde d'abord : la météo est refusée. */
  VERIFIER(api->load_weather(s, c, "calme", NULL, 0) == DS_OK && api->load_world(s, c, "titan") == DS_OK);
  refuse_monde(api->load_weather(s, c, "rafales", NULL, 0), DS_ERROR_WIND, "Titan");
  VERIFIER(api->get_world(s, &w) == DS_OK && w.wind_max_mps == 3 && w.rho > 5 && w.gravity == 1.35);
  VERIFIER(!strcmp((char *)w.sky, "titan") && w.start_height_m == 0);
  VERIFIER(api->get_vehicle(s, 0, &v) == DS_OK && v.hover_rad_s > 185 && v.hover_rad_s < 191);
  refuse_monde(api->choose_vehicle(s, 0, c, "whoop-65-1s"), DS_ERROR_FAILED, "etherfpv.base/5inch-6s");
  VERIFIER(api->choose_vehicle(s, 0, c, "5inch-6s") == DS_OK);
  DsEnvironment terre = {9.80665, 1.225, 340.0, 1.0, 1.0, {0, 0, 0}};
  refuse_monde(api->set_environment(s, &terre), DS_ERROR_STATE, "air");
  refuse_monde(api->start(s, "/absent.elf", "/absent.txt", "/tmp", 1), DS_ERROR_ARGUMENT, "réglages");

  /* Sans air, pas de course, dans les deux ordres. */
  charger(PARCOURS);
  VERIFIER(api->load_mode(s, c, "contre-la-montre") == DS_OK);
  refuse_monde(api->load_world(s, c, "lune"), DS_ERROR_FAILED, "Pas d'air");
  VERIFIER(api->load_mode(s, c, "vol-libre") == DS_OK && api->load_world(s, c, "lune") == DS_OK);
  refuse_monde(api->load_mode(s, c, "contre-la-montre"), DS_ERROR_FAILED, "Pas d'air");
  VERIFIER(api->get_world(s, &w) == DS_OK && w.rho == 0 && w.start_height_m == 10);

  /* Adversaires et leçons : sur Terre seulement, dans les deux ordres, même avec le bon drone. */
  VERIFIER(api->load_world(s, c, "titan") == DS_OK && api->load_mode(s, c, "contre-la-montre") == DS_OK);
  refuse_monde(api->load_mode(s, c, "course-ordinateur"), DS_ERROR_FAILED, "sur Terre");
  charger_du_catalogue(c, "terrain-ecole");
  refuse_monde(api->load_mode(s, c, "lecon-1"), DS_ERROR_LESSON, "sur Terre");
  VERIFIER(api->load_world(s, NULL, NULL) == DS_OK);
  for (int k = 0; k < 2; k++) {
    VERIFIER(api->load_mode(s, c, k ? "course-ordinateur" : "lecon-1") == DS_OK);
    refuse_monde(api->load_world(s, c, "titan"), k ? DS_ERROR_FAILED : DS_ERROR_LESSON, "sur Terre");
  }
  VERIFIER(api->load_mode(s, c, "vol-libre") == DS_OK);

  /* De retour sur Terre, le drone est à choisir de nouveau, parmi tous. */
  VERIFIER(api->load_world(s, NULL, NULL) == DS_OK && api->get_world(s, &w) == DS_ERROR_STATE);
  VERIFIER(api->get_vehicle(s, 0, &v) == DS_ERROR_STATE);
  VERIFIER(api->choose_vehicle(s, 0, c, "5inch-6s") == DS_OK && api->get_vehicle(s, 0, &v) == DS_OK);
  VERIFIER(v.hover_rad_s > 1050 && api->load_weather(s, c, "rafales", NULL, 0) == DS_OK);

  /* L'air de Titan ne suit pas le joueur sur Terre, qu'il vienne de `load_world` ou de `set_environment`. */
  const DsEnvironment titan = {1.35, 5.39, 195.0, 1.0, 1.0, {0, 0, 0}};
  DsWeather air;
  for (int k = 0; k < 2; k++) {
    VERIFIER(api->set_weather(s, NULL, 0, NULL, 0) == DS_OK);
    VERIFIER((k ? api->set_environment(s, &titan) : api->load_world(s, c, "titan")) == DS_OK);
    VERIFIER(api->load_weather(s, c, "calme", NULL, 0) == DS_OK);
    VERIFIER(api->get_weather(s, &air) == DS_OK && air.rho > 5);
    VERIFIER(api->load_world(s, NULL, NULL) == DS_OK && api->get_weather(s, &air) == DS_OK && air.rho < 1.4);
  }

  /* Drone martien choisi dans l'air de Mars, puis l'air de la Terre : pas de départ. */
  const DsEnvironment mars = {3.73, 0.017, 233.1, 1.0, 1.0, {0, 0, 0}};
  VERIFIER(api->set_environment(s, &mars) == DS_OK && api->choose_vehicle(s, 0, c, "mars-5kg") == DS_OK);
  VERIFIER(api->set_environment(s, &terre) == DS_OK);
  refuse_monde(api->start(s, "/absent.elf", NULL, "/tmp", 1), DS_ERROR_AIR, "fait pour un air de 0.017");

  refuse_monde(api->reset_world_settings(s), DS_ERROR_STATE, "Terre");
  VERIFIER(api->close_catalog(c) == DS_OK && api->destroy(s) == DS_OK);
  s = NULL;
}

/* Copie de la base, abîmée après puis avant l'ouverture. */
static void catalogue_abime(const char *base) {
  char dossier[] = "/tmp/essai-base-XXXXXX", ici[128], ordre[1024];
  DsCatalog *c;
  DsPackage *p;
  char erreur[512];
  VERIFIER(mkdtemp(dossier));
  snprintf(ici, sizeof ici, "%s/base", dossier);
  snprintf(ordre, sizeof ordre, "cp -r '%s' '%s'", base, ici);
  VERIFIER(system(ordre) == 0);
  VERIFIER(api->open_catalog(ici, &c, erreur, sizeof erreur) == DS_OK);
  VERIFIER(api->create(NULL, &s) == DS_OK && api->choose_vehicle(s, 0, c, "5inch-6s") == DS_OK);
  snprintf(ordre, sizeof ordre,
           "cd '%s/data' && printf X | dd of=maps/bando/1.2.0.dsmap/decor.dscol bs=1 seek=200 conv=notrunc status=none "
           "&& rm drones/whoop-65-1s/betaflight.txt", ici);
  VERIFIER(system(ordre) == 0);
  refuse_carte(c, "bando", "bando/1.2.0.dsmap/decor.dscol");
  refuse_drone(c, "whoop-65-1s", "whoop-65-1s/betaflight.txt");
  /* Le reste sert encore. */
  VERIFIER(api->open_map(c, "piece", &p, erreur, sizeof erreur) == DS_OK && api->close_package(p) == DS_OK);
  VERIFIER(api->choose_vehicle(s, 0, c, "reference-5inch-6s") == DS_OK);
  VERIFIER(api->close_catalog(c) == DS_OK && api->destroy(s) == DS_OK);
  s = NULL;
  /* À la réouverture, la liste dit ce qui manque ou ce qui a changé de taille. Une empreinte fausse
   * à taille égale (bando) ne se voit qu'au choix. */
  snprintf(ordre, sizeof ordre, "printf X >> '%s/data/drones/5inch-6s/physics.toml'", ici);
  VERIFIER(system(ordre) == 0);
  DsCatalogView v;
  VERIFIER(api->open_catalog(ici, &c, erreur, sizeof erreur) == DS_OK && api->catalog_view(c, &v) == DS_OK);
  const uint32_t etats[6] = {DS_CONTENT_DAMAGED, DS_CONTENT_AVAILABLE, DS_CONTENT_MISSING,
                             DS_CONTENT_AVAILABLE, DS_CONTENT_AVAILABLE, DS_CONTENT_AVAILABLE};
  for (uint32_t k = 0; k < 6; k++) VERIFIER(v.contents[k].state == etats[k] && !v.contents[k].problem[0] == !etats[k]);
  VERIFIER(strstr(v.contents[2].problem, "whoop-65-1s/betaflight.txt"));
  refuse_carte(c, "bando", "bando/1.2.0.dsmap/decor.dscol");
  VERIFIER(api->close_catalog(c) == DS_OK);
  for (uint32_t k = 0; k < 6; k++) VERIFIER(!v.contents[k].calibrated);
  /* Seul le drone déclaré calé l'est. */
  snprintf(ordre, sizeof ordre, "sed -i '/^path = \"data\\/drones\\/reference-5inch-6s\"$/a calibrated = true' '%s/extension.toml'", ici);
  VERIFIER(system(ordre) == 0);
  VERIFIER(api->open_catalog(ici, &c, erreur, sizeof erreur) == DS_OK && api->catalog_view(c, &v) == DS_OK);
  for (uint32_t k = 0; k < 6; k++) VERIFIER(v.contents[k].calibrated == (k == 1));
  VERIFIER(api->close_catalog(c) == DS_OK);
  /* Un fichier hors de tout contenu refuse l'extension. */
  snprintf(ordre, sizeof ordre, "touch '%s/notes.md'", ici);
  VERIFIER(system(ordre) == 0);
  VERIFIER(api->open_catalog(ici, &c, erreur, sizeof erreur) == DS_ERROR_FAILED && !c && strstr(erreur, "notes.md"));
  snprintf(ordre, sizeof ordre, "rm -r '%s'", dossier);
  VERIFIER(system(ordre) == 0);
}

/* Bibliothèque ouverte, avec ce nombre de contenus et d'extensions. */
static DsCatalog *ouvrir_tout(const char *base, const char *racine, uint32_t contenus, DsExtensionsView *x) {
  DsCatalog *c;
  DsCatalogView v;
  char m[512] = "";
  if (api->open_library(base, racine, &c, m, sizeof m) != DS_OK) fprintf(stderr, "%s\n", m);
  VERIFIER(c && api->catalog_view(c, &v) == DS_OK && api->catalog_extensions(c, x) == DS_OK);
  VERIFIER(v.count == contenus);
  for (uint32_t k = 0; k < v.count; k++) VERIFIER(v.contents[k].community == (k >= 35));
  return c;
}

/* Trouver, installer, voler, retirer, comme le menu. `archives` : ami.meteo 1.0.0 et 1.1.0, et une archive piégée. */
static void extensions(const char *base, const char *archives) {
  char dossier[] = "/tmp/essai-extensions-XXXXXX", racine[128], ordre[1024], m[1024];
  DsExtensionsView x;
  DsOffers *o = NULL, *vieux;
  DsWeather w;
  const char *dossier_vide = "/absent";
  VERIFIER(archives && mkdtemp(dossier));
  snprintf(racine, sizeof racine, "%s/extensions", dossier);
  /* Rien d'installé, dossiers absents : la base seule, sans rien créer. */
  VERIFIER(api->clean_extensions(racine, m, sizeof m) == DS_OK && !m[0]);
  VERIFIER(api->list_offers(dossier_vide, racine, &o, m, sizeof m) == DS_OK && api->offers_view(o, &x) == DS_OK && !x.count);
  VERIFIER(api->close_offers(o) == DS_OK && api->close_offers(NULL) == DS_OK);
  VERIFIER(api->close_catalog(ouvrir_tout(base, racine, 35, &x)) == DS_OK && !x.count && access(racine, F_OK));
  VERIFIER(api->close_catalog(ouvrir_tout(base, NULL, 35, &x)) == DS_OK && !x.count);

  /* Ce qui est montré avant de confirmer. */
  VERIFIER(api->list_offers(archives, racine, &o, m, sizeof m) == DS_OK && api->offers_view(o, &x) == DS_OK && x.count == 3);
  const DsExtension *un = &x.extensions[0], *deux = &x.extensions[1], *piege = &x.extensions[2];
  VERIFIER(!strcmp(un->id, "ami.meteo") && !strcmp(un->title_fr, "Vents d'ami") && !strcmp(un->title_en, "Friend's winds"));
  VERIFIER(!strcmp(un->author, "Ami") && !strcmp(un->version, "1.0.0") && !strcmp(deux->version, "1.1.0"));
  VERIFIER(un->status == DS_EXTENSION_COMMUNITY && un->state == DS_CONTENT_AVAILABLE && un->bytes > 100);
  VERIFIER(un->content_count == 1 && !strcmp(un->contents[0].id, "ami.meteo/doux"));
  VERIFIER(!strcmp(un->contents[0].kind, "weather") && !strcmp(un->contents[0].title_fr, "Doux") && un->contents[0].community);
  VERIFIER(piege->state == DS_CONTENT_REFUSED && piege->problem[0] && !piege->id[0] && !piege->contents);
  VERIFIER(piege->status == DS_EXTENSION_UNKNOWN && strstr(piege->archive, "piege.dext"));

  /* Refus : rien n'est écrit. */
  VERIFIER(api->install_extension(NULL, racine, un->shown, 0, m, sizeof m) == DS_ERROR_ARGUMENT);
  VERIFIER(api->install_extension(un->archive, NULL, un->shown, 0, m, sizeof m) == DS_ERROR_ARGUMENT);
  VERIFIER(api->install_extension(un->archive, "", un->shown, 0, m, sizeof m) == DS_ERROR_ARGUMENT);
  VERIFIER(api->install_extension(un->archive, racine, NULL, 0, m, sizeof m) == DS_ERROR_ARGUMENT);
  VERIFIER(api->install_extension(un->archive, racine, deux->shown, 0, m, sizeof m) == DS_ERROR_FAILED && m[0]);
  VERIFIER(api->install_extension("/absent.dext", racine, un->shown, 0, m, sizeof m) == DS_ERROR_FAILED);
  VERIFIER(!strcmp(m, "/absent.dext : fichier ou dossier absent (erreur système 2)"));
  VERIFIER(api->install_extension(piege->archive, racine, piege->shown, 0, m, sizeof m) == DS_ERROR_FAILED && m[0]);
  VERIFIER(api->remove_extension(racine, "ami.meteo", m, sizeof m) == DS_ERROR_FAILED && strstr(m, "ami.meteo"));
  VERIFIER(api->close_catalog(ouvrir_tout(base, racine, 35, &x)) == DS_OK && !x.count);

  VERIFIER(api->offers_view(o, &x) == DS_OK);
  VERIFIER(api->install_extension(un->archive, racine, un->shown, 0, m, sizeof m) == DS_OK && !m[0]);
  VERIFIER(api->install_extension(un->archive, racine, un->shown, 0, m, sizeof m) == DS_OK);
  DsExtensionsView y;
  DsCatalog *avant = ouvrir_tout(base, racine, 36, &y);
  VERIFIER(y.count == 1 && !strcmp(y.extensions[0].id, "ami.meteo") && !strcmp(y.extensions[0].title_fr, "Vents d'ami"));
  VERIFIER(!strcmp(y.extensions[0].author, "Ami") && y.extensions[0].bytes == un->bytes && !y.extensions[0].backup[0]);
  VERIFIER(y.extensions[0].status == DS_EXTENSION_COMMUNITY && y.extensions[0].content_count == 1);
  VERIFIER(api->create(NULL, &s) == DS_OK && api->load_weather(s, avant, "ami.meteo/doux", NULL, 0) == DS_OK);
  VERIFIER(api->get_weather(s, &w) == DS_OK && proche(w.wind_mps, 3.5));

  /* Une mise à jour ne change pas le catalogue déjà ouvert. */
  VERIFIER(api->install_extension(deux->archive, racine, deux->shown, 0, m, sizeof m) == DS_OK);
  VERIFIER(!strcmp(y.extensions[0].version, "1.0.0") && api->load_weather(s, avant, "ami.meteo/doux", NULL, 0) == DS_OK);
  VERIFIER(api->get_weather(s, &w) == DS_OK && proche(w.wind_mps, 3.5) && api->close_catalog(avant) == DS_OK);
  DsCatalog *c = ouvrir_tout(base, racine, 36, &y);
  VERIFIER(!strcmp(y.extensions[0].version, "1.1.0") && !strcmp(y.extensions[0].backup, "1.0.0"));
  VERIFIER(api->load_weather(s, c, "ami.meteo/doux", NULL, 0) == DS_OK && api->get_weather(s, &w) == DS_OK && proche(w.wind_mps, 4));
  VERIFIER(api->close_catalog(c) == DS_OK);
  /* Plus ancienne : dit d'avance, refusé sans confirmation, permis avec. */
  VERIFIER(api->list_offers(archives, racine, &vieux, m, sizeof m) == DS_OK && api->offers_view(vieux, &x) == DS_OK);
  VERIFIER(!strcmp(x.extensions[0].newer, "1.1.0") && !x.extensions[1].newer[0] && !un->newer[0]);
  VERIFIER(api->close_offers(vieux) == DS_OK);
  VERIFIER(api->install_extension(un->archive, racine, un->shown, 0, m, sizeof m) == DS_ERROR_FAILED && strstr(m, "plus ancienne"));
  VERIFIER(api->install_extension(un->archive, racine, un->shown, 1, m, sizeof m) == DS_OK);
  VERIFIER(api->install_extension(deux->archive, racine, deux->shown, 0, m, sizeof m) == DS_OK);
  VERIFIER(api->restore_extension(racine, "ami.meteo", m, sizeof m) == DS_OK);
  VERIFIER(api->restore_extension(racine, "ami.autre", m, sizeof m) == DS_ERROR_FAILED && strstr(m, "ami.autre"));
  c = ouvrir_tout(base, racine, 36, &y);
  VERIFIER(!strcmp(y.extensions[0].version, "1.0.0") && !strcmp(y.extensions[0].backup, "1.1.0") && api->close_catalog(c) == DS_OK);

  /* Abîmée, puis un reste impossible à effacer : dits, et la base sert. */
  snprintf(ordre, sizeof ordre, "cd '%s' && printf X >>ami.meteo/1.0.0/data/weather/doux.toml && "
           "mkdir .retire-autre.ici && touch .retire-autre.ici/a && chmod 500 .retire-autre.ici", racine);
  VERIFIER(system(ordre) == 0);
  VERIFIER(api->clean_extensions(racine, m, sizeof m) == DS_OK && strstr(m, ".retire-autre.ici"));
  c = ouvrir_tout(base, racine, 36, &y);
  VERIFIER(y.count == 1 && y.extensions[0].state == DS_CONTENT_DAMAGED && strstr(y.extensions[0].problem, "doux.toml"));
  VERIFIER(api->load_weather(s, c, "ami.meteo/doux", NULL, 0) == DS_ERROR_FAILED);
  VERIFIER(api->load_weather(s, c, "brise", NULL, 0) == DS_OK && api->close_catalog(c) == DS_OK);
  snprintf(ordre, sizeof ordre, "printf X >>'%s/ami.meteo/1.0.0/extension.toml'", racine);
  VERIFIER(system(ordre) == 0);
  c = ouvrir_tout(base, racine, 35, &y);
  VERIFIER(y.count == 1 && y.extensions[0].state == DS_CONTENT_REFUSED && !y.extensions[0].title_fr[0]);
  VERIFIER(api->load_weather(s, c, "ami.meteo/doux", NULL, 0) == DS_ERROR_FAILED);
  api->last_error(s, m, sizeof m);
  VERIFIER(strstr(m, "ami.meteo/doux") && api->close_catalog(c) == DS_OK);

  VERIFIER(api->remove_extension(racine, NULL, m, sizeof m) == DS_ERROR_ARGUMENT);
  VERIFIER(api->remove_extension(racine, "../extensions", m, sizeof m) == DS_ERROR_FAILED);
  VERIFIER(api->remove_extension(racine, "ami.meteo", m, sizeof m) == DS_OK && !m[0]);
  VERIFIER(api->close_catalog(ouvrir_tout(base, racine, 35, &y)) == DS_OK && !y.count);
  VERIFIER(api->close_offers(o) == DS_OK && api->destroy(s) == DS_OK);
  s = NULL;
  snprintf(ordre, sizeof ordre, "chmod -R u+w '%s' && rm -r '%s'", dossier, dossier);
  VERIFIER(system(ordre) == 0);
}

static void voies(uint16_t roulis, uint16_t tangage, uint16_t gaz, int arme) {
  uint16_t c[16] = {roulis, tangage, gaz, 1500, arme ? 2000 : 1000, 2000};
  for (int i = 6; i < 16; i++) c[i] = 1000;
  VERIFIER(api->set_channels(s, 0, c) == DS_OK);
}

static double manquant(const DsDamage *d) {
  double total = 0;
  for (int k = 0; k < 16; k++) total += d->blade_missing[k / 4][k % 4];
  return total;
}

/* Drone et réglages du catalogue, rendu avant le départ. */
static void vol(const char *base, char **a) {
  DsSeatState e;
  DsGameState g;
  DsCatalog *c;
  VERIFIER(api->open_catalog(base, &c, NULL, 0) == DS_OK && api->create(NULL, &s) == DS_OK);
  VERIFIER(api->choose_vehicle(s, 0, c, "5inch-6s") == DS_OK);
  VERIFIER(api->choose_vehicle(s, 0, c, "absent") == DS_ERROR_FAILED);
  charger(PARCOURS);
  VERIFIER(api->load_mode(s, c, "contre-la-montre") == DS_OK);
  VERIFIER(api->set_input_source(s, 0, DS_INPUT_TEST_RADIO + 1) == DS_ERROR_ARGUMENT);
  VERIFIER(api->set_input_source(s, 0, DS_INPUT_CALLER) == DS_OK);
  voies(1500, 1500, 1000, 0);
  VERIFIER(api->set_damage(s, DS_DAMAGE_SIMPLIFIED) == DS_OK);
  VERIFIER(api->load_weather(s, c, "brise", NULL, 0) == DS_OK);
  VERIFIER(api->start(s, a[0], NULL, a[2], 1) == DS_OK);
  VERIFIER(api->start(s, a[0], NULL, a[2], 1) == DS_ERROR_STATE);
  VERIFIER(api->choose_vehicle(s, 0, c, "whoop-65-1s") == DS_ERROR_STATE);
  double debut = maintenant();
  do {
    dormir(0.02), evenements();
    VERIFIER(api->sample(s, 0, 0.0, &e) == DS_OK);
    VERIFIER(maintenant() - debut < 25 && !VU(DS_EVENT_FAILED));
  } while (e.phase != DS_PHASE_FLYING || !e.has_report || e.arming_blocks);
  printf("Prêt à armer en %.1f s\n", maintenant() - debut);
  VERIFIER(api->get_game_state(s, 0, &g) == DS_OK && g.kind == DS_MODE_RACE && g.ready && !g.lap_running);
  VERIFIER(g.next_gate == 0 && g.next_forward == 1 && g.place == DS_PLACE_INSIDE && g.worst_pass == UINT32_MAX);
  voies(1500, 1500, 1000, 1);
  for (debut = maintenant(); !e.armed; dormir(0.02)) {
    VERIFIER(maintenant() - debut < 3);
    api->sample(s, 0, 0.0, &e);
  }
  VERIFIER(api->get_game_state(s, 0, &g) == DS_OK && !g.ready);
  /* Gaz réglés sur la vitesse verticale, puis penché vers l'avant à travers le portique. */
  for (debut = maintenant(); maintenant() - debut < 6 && !VU(DS_EVENT_GATE); dormir(0.01)) {
    VERIFIER(api->sample(s, 0, 0.016, &e) == DS_OK);
    double cible = 1.5 * (2.0 - e.position_m[2]);
    double gaz = 1270 + 120 * (cible - e.velocity_mps[2]);
    gaz = gaz < 1050 ? 1050 : gaz > 1600 ? 1600 : gaz;
    voies(1500, e.position_m[2] > 1.0 ? 1650 : 1500, (uint16_t)gaz, 1);
    evenements();
  }
  printf("Portique : x %.2f m, hauteur %.2f m, %.1f V, %.1f A\n", e.position_m[0], e.position_m[2],
         e.battery_v, e.current_a);
  VERIFIER(VU(DS_EVENT_GATE));
  VERIFIER(api->set_weather(s, NULL, 0, NULL, 0) == DS_ERROR_FAILED); /* armé */
  /* Le portique est aussi la ligne : le temps part, s'arrête en pause, puis reprend. */
  VERIFIER(JEU(DS_GAME_ARMED) && JEU(DS_GAME_TAKEOFF) && JEU(DS_GAME_GATE) && JEU(DS_GAME_LAP_START));
  uint64_t temps[4];
  for (int k = 0; k < 4; k++) {
    if (k == 2) VERIFIER(api->set_paused(s, 1) == DS_OK);
    dormir(0.1);
    if (k == 3) dormir(0.2);
    VERIFIER(api->get_game_state(s, 0.016, &g) == DS_OK && g.lap_running && !g.laps && !g.has_delta);
    temps[k] = g.lap_ns;
  }
  VERIFIER(temps[1] > temps[0] + 50000000 && temps[3] == temps[2] && temps[2] >= temps[1]);
  VERIFIER(g.unranked == (DS_UNRANKED_DAMAGE | DS_UNRANKED_WEATHER | DS_UNRANKED_DEVICE));
  VERIFIER(api->set_paused(s, 0) == DS_OK);
  /* Piqué vers le sol : les hélices avant touchent. */
  for (debut = maintenant(); maintenant() - debut < 5 && !VU(DS_EVENT_DAMAGE); dormir(0.01))
    voies(1500, 2000, 1250, 1), evenements();
  DsDamage d;
  VERIFIER(VU(DS_EVENT_DAMAGE) && api->get_damage(s, 0, &d) == DS_OK);
  VERIFIER(d.level == DS_DAMAGE_SIMPLIFIED && d.blade_count == 3 && manquant(&d) > 0);
  printf("Choc : %.2f pale en moins\n", manquant(&d));
  VERIFIER(api->repair(s, 0) == DS_ERROR_FAILED && api->set_damage(s, DS_DAMAGE_OFF) == DS_ERROR_FAILED);
  /* Armé : ni réparation de terrain ni drone retourné. Les dégâts sont dits en deux langues. */
  DsText etat;
  VERIFIER(api->mend(s, 0) == DS_ERROR_FAILED && api->upright(s, 0) == DS_ERROR_FAILED);
  VERIFIER(api->get_damage_text(s, 0, &etat) == DS_OK);
  VERIFIER(strstr((char *)etat.fr, "lice") && strstr((char *)etat.en, "propeller"));
  printf("État : %s\n", (char *)etat.fr);
  VERIFIER(api->sample(s, 0, 0.0, &e) == DS_OK);
  double meteo = e.weather_time_s;
  VERIFIER(api->game_command(s, DS_COMMAND_RESTART) == DS_OK);
  voies(1500, 1500, 1000, 0);
  dormir(1.0);
  evenements();
  VERIFIER(JEU(DS_GAME_RESPAWN) && api->get_game_state(s, 0, &g) == DS_OK && !g.lap_running);
  VERIFIER(api->sample(s, 0, 0.0, &e) == DS_OK);
  VERIFIER(!e.armed && e.position_m[0] < 0.2 && e.position_m[2] < 0.2);
  VERIFIER(api->get_damage(s, 0, &d) == DS_OK && manquant(&d) == 0);
  VERIFIER(d.verdict == DS_VERDICT_FIT && !d.overturned);
  VERIFIER(api->get_damage_text(s, 0, &etat) == DS_OK && !etat.fr[0] && !etat.en[0]);
  /* En course, ni réparation de terrain ni drone retourné : le drone abîmé se remplace au départ. */
  VERIFIER(api->mend(s, 0) == DS_ERROR_STATE && api->upright(s, 0) == DS_ERROR_STATE);
  /* Même vent qu'au départ, dont le temps repart de zéro ; puis un autre, drone au sol ; puis plus aucun. */
  double p[2][3] = {{0, 0, 3}, {0, 0, 10}}, v1[2][3], tableau[257 * 3] = {0};
  DsWeather w;
  VERIFIER(meteo > 1 && e.weather_time_s < meteo && api->get_weather(s, &w) == DS_OK && proche(w.wind_mps, 3));
  VERIFIER(api->sample_wind(s, p[0], 2, 0.016, v1[0]) == DS_OK);
  VERIFIER(v1[1][0] > 0.5 && v1[1][1] > 0 && v1[1][0] != v1[0][0]); /* vers l'est-nord-est */
  VERIFIER(api->sample_wind(s, tableau, 256, 0, tableau) == DS_OK);
  VERIFIER(api->sample_wind(s, tableau, 257, 0, tableau) == DS_ERROR_ARGUMENT);
  VERIFIER(api->sample_wind(s, NULL, 1, 0, tableau) == DS_ERROR_ARGUMENT);
  VERIFIER(api->sample_wind(s, tableau, 1, 0, NULL) == DS_ERROR_ARGUMENT);
  VERIFIER(api->sample_wind(s, p[0], 2, -1, v1[0]) == DS_ERROR_ARGUMENT);
  p[1][1] = __builtin_nan("");
  VERIFIER(api->sample_wind(s, p[0], 2, 0, v1[0]) == DS_ERROR_ARGUMENT);
  p[1][1] = __builtin_inf();
  VERIFIER(api->sample_wind(s, p[0], 2, 0, v1[0]) == DS_ERROR_ARGUMENT);
  VERIFIER(api->load_weather(s, c, "rafales", NULL, 0) == DS_OK);
  dormir(0.1);
  VERIFIER(api->get_weather(s, &w) == DS_OK && proche(w.wind_mps, 7));
  VERIFIER(api->sample(s, 0, 0.0, &e) == DS_OK && e.weather_time_s < 1);
  VERIFIER(api->set_weather(s, NULL, 0, NULL, 0) == DS_OK);
  dormir(0.1);
  VERIFIER(api->get_weather(s, &w) == DS_ERROR_STATE && api->sample_wind(s, p[0], 1, 0, v1[0]) == DS_OK && v1[0][0] == 0);
  /* Premier vol : ses réglages sont notés faits pour ce drone, donc pas pour un autre. */
  uint32_t reglages = 9;
  VERIFIER(api->drone_prepared(c, "5inch-6s", NULL, a[2], &reglages) == DS_OK && reglages == DS_PREPARED_READY);
  VERIFIER(api->drone_prepared(c, "reference-5inch-6s", NULL, a[2], &reglages) == DS_OK && reglages == DS_PREPARED_READY);
  VERIFIER(api->close_catalog(c) == DS_OK);
  DsStats m;
  VERIFIER(api->get_stats(s, &m) == DS_OK && m.steps > 1000);
  debut = maintenant();
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
  printf("Fermeture en %.0f ms\n", 1e3 * (maintenant() - debut));
}

/* Changer de météo en vol sur une carte à murs : l'ancienne souffle jusqu'à ce que la nouvelle soit prête et le
   drone au sol. */
static void vent_en_vol(const char *base, char **a) {
  DsSeatState e;
  DsCatalog *c;
  DsWeather w;
  VERIFIER(api->open_catalog(base, &c, NULL, 0) == DS_OK && api->create(NULL, &s) == DS_OK);
  VERIFIER(api->choose_vehicle(s, 0, c, "5inch-6s") == DS_OK && api->set_input_source(s, 0, DS_INPUT_CALLER) == DS_OK);
  decor(c, "bando");
  VERIFIER(api->load_weather(s, c, "venteux", NULL, 1) == DS_OK);
  voies(1500, 1500, 1000, 0);
  VERIFIER(api->start(s, a[0], NULL, a[2], 1) == DS_OK);
  double debut = maintenant();
  do {
    dormir(0.02), evenements();
    VERIFIER(api->sample(s, 0, 0.0, &e) == DS_OK && maintenant() - debut < 25 && !VU(DS_EVENT_FAILED));
  } while (e.phase != DS_PHASE_FLYING || !e.has_report || e.arming_blocks);
  VERIFIER(api->get_weather(s, &w) == DS_OK && w.obstacles == DS_OBSTACLES_FELT && w.shelter == 0 && proche(w.wind_mps, 6));
  vus = 0;
  VERIFIER(api->load_weather(s, c, "rafales", NULL, 0) == DS_OK);
  VERIFIER(api->get_weather(s, &w) == DS_OK && w.obstacles == DS_OBSTACLES_PENDING && proche(w.wind_mps, 6));
  for (debut = maintenant(); !VU(DS_EVENT_WEATHER); dormir(0.01), evenements())
    VERIFIER(maintenant() - debut < 60);
  printf("Autre vent prêt en %.2f s\n", maintenant() - debut);
  VERIFIER(api->get_weather(s, &w) == DS_OK && w.obstacles == DS_OBSTACLES_FELT && proche(w.wind_mps, 7));
  /* Armé avant la fin du calcul : rien ne change avant le désarmement. */
  vus = 0;
  VERIFIER(api->load_weather(s, c, "venteux", NULL, 0) == DS_OK);
  voies(1500, 1500, 1000, 1);
  for (debut = maintenant(); maintenant() - debut < 4; dormir(0.02)) evenements();
  VERIFIER(api->sample(s, 0, 0.0, &e) == DS_OK && e.armed && !VU(DS_EVENT_WEATHER) && !VU(DS_EVENT_REFUSED));
  VERIFIER(api->get_weather(s, &w) == DS_OK && w.obstacles == DS_OBSTACLES_PENDING && proche(w.wind_mps, 7));
  /* Autre air demandé, drone armé : refusé, et la session garde celui du vol. */
  const DsEnvironment titan = {1.35, 5.39, 195.0, 1.0, 1.0, {0, 0, 0}};
  const double air = w.rho;
  const int32_t refus = api->set_environment(s, &titan);
  VERIFIER(api->get_weather(s, &w) == DS_OK && w.rho == air && proche(w.wind_mps, 7));
  refuse_monde(refus, DS_ERROR_FAILED, "Désarmez");
  voies(1500, 1500, 1000, 0);
  for (debut = maintenant(); !VU(DS_EVENT_WEATHER); dormir(0.01), evenements())
    VERIFIER(maintenant() - debut < 5);
  VERIFIER(api->get_weather(s, &w) == DS_OK && w.obstacles == DS_OBSTACLES_FELT && proche(w.wind_mps, 6));
  /* Un calcul en cours n'empêche pas de fermer. */
  VERIFIER(api->load_weather(s, c, "rafales", NULL, 0) == DS_OK);
  VERIFIER(api->close_catalog(c) == DS_OK && api->destroy(s) == DS_OK);
  s = NULL;
}

static uint32_t dernier_record; /* bits 1 et 2 : tour, trois tours */
static double temps_record;
static uint32_t raisons_tour; /* du dernier tour */
static int vent; /* vol dans la brise, graine 77, abri 0,5 : non classé */
static int fantomes; /* poses vues au dernier vol */
static void evenements_records(void) {
  DsEvent e[8];
  uint32_t n;
  do {
    VERIFIER(api->poll_events(s, e, 8, &n) == DS_OK);
    for (uint32_t i = 0; i < n; i++) {
      vus |= 1u << e[i].kind;
      if (e[i].text[0]) printf("  %s\n", e[i].text);
      if (e[i].kind == DS_EVENT_GAME && e[i].object == DS_GAME_LAP) raisons_tour = (uint32_t)e[i].data[2];
      if (e[i].kind != DS_EVENT_RECORD) continue;
      if (e[i].object == DS_RECORD_NOTE) {
        /* Machine chargée : la série de trois tours est refusée, et c'est dit. */
        VERIFIER(e[i].data[0] == DS_NOTE_SLOWED && strstr((const char *)e[i].text, "simulation ralentie dans l'un d'eux"));
        continue;
      }
      dernier_record |= 1u << e[i].object;
      if (e[i].object == DS_RECORD_LAP) temps_record = e[i].data[0];
      VERIFIER(e[i].data[1] == !vent); /* classé */
    }
  } while (n == 8);
}

/* Rend le drone au sol, armé. */
static DsSeatState armer(const DsCatalog *c, char **a, const char *racine, const char *lieu, const char *mode) {
  DsSeatState e;
  DsPackage *p;
  DsPackageView carte;
  uint32_t demande;
  dernier_record = 0;
  VERIFIER(api->create(NULL, &s) == DS_OK && api->choose_vehicle(s, 0, c, "5inch-6s") == DS_OK);
  VERIFIER(api->open_map(c, lieu, &p, NULL, 0) == DS_OK && api->package_view(p, &carte) == DS_OK);
  VERIFIER(api->load_map(s, carte.dscol, carte.dscol_len, carte.course, carte.course_len, carte.map_hash,
                         &demande) == DS_OK && api->close_package(p) == DS_OK);
  for (vus = 0; !VU(DS_EVENT_REQUEST_DONE); dormir(0.01)) evenements_records();
  VERIFIER(api->load_mode(s, c, mode) == DS_OK);
  VERIFIER(api->set_input_source(s, 0, DS_INPUT_TEST_RADIO) == DS_OK);
  const uint64_t graine = 77;
  if (vent) VERIFIER(api->load_weather(s, c, "brise", &graine, 0.5) == DS_OK);
  if (racine) VERIFIER(api->open_profile(s, racine, "essai") == DS_OK);
  VERIFIER(api->note_view(s, "manga", "evening") == DS_OK && api->note_map(s, lieu) == DS_OK);
  voies(1500, 1500, 1000, 0);
  VERIFIER(api->start(s, a[0], NULL, a[2], 1) == DS_OK);
  VERIFIER(api->note_view(s, "manga", "evening") == DS_ERROR_STATE && api->note_map(s, lieu) == DS_ERROR_STATE);
  VERIFIER(api->open_profile(s, "/tmp", "essai") == DS_ERROR_STATE);
  double debut = maintenant();
  do {
    dormir(0.02), evenements_records();
    VERIFIER(api->sample(s, 0, 0.0, &e) == DS_OK);
    VERIFIER(maintenant() - debut < 25 && !VU(DS_EVENT_FAILED));
  } while (e.phase != DS_PHASE_FLYING || !e.has_report || e.arming_blocks);
  voies(1500, 1500, 1000, 1);
  for (debut = maintenant(); !e.armed; dormir(0.02)) VERIFIER(maintenant() - debut < 3 && api->sample(s, 0, 0, &e) == DS_OK);
  return e;
}

#define TOUR (1u << DS_RECORD_LAP)
#define TROIS_TOURS (1u << DS_RECORD_THREE_LAPS)
/* Aller-retour à travers le portique, en mode Angle, jusqu'à un temps valable pour `tours` tours, 1 ou 3 : une
   simulation ralentie par la machine n'en donne pas, et le vol continue. Attend les records `attendus`, rend
   l'état du jeu, puis ferme. */
static DsGameState voler_tours(const DsCatalog *c, char **a, const char *racine, uint32_t tours, uint32_t attendus) {
  DsSeatState e = armer(c, a, racine, "anneau-10", "contre-la-montre");
  DsGameState g = {0};
  double debut;
  const double x0 = e.position_m[0], y0 = e.position_m[1];
  double but = 0, ecart_max = 0;
  fantomes = 0;
  for (debut = maintenant(); !(tours == 3 ? g.best_three_ns : g.best_lap_ns); dormir(0.01)) {
    VERIFIER(maintenant() - debut < 60);
    VERIFIER(api->sample(s, 0, 0.016, &e) == DS_OK && api->get_game_state(s, 0.016, &g) == DS_OK);
    const double x = e.position_m[0] - x0, y = e.position_m[1] - y0;
    /* Portique à 3 m : de 1 à 5 m, puis retour. */
    if (e.position_m[2] > 1.5) but = g.next_forward ? 5 : 1;
    double gaz = 1270 + 120 * (1.5 * (2.0 - e.position_m[2]) - e.velocity_mps[2]);
    double tangage = 1500 + 60 * (but - x) - 60 * e.velocity_mps[0];
    double roulis = 1500 - 60 * (0 - y) + 60 * e.velocity_mps[1];
#define BORNE(v, bas, haut) (uint16_t)((v) < (bas) ? (bas) : (v) > (haut) ? (haut) : (v))
    voies(BORNE(roulis, 1350, 1650), BORNE(tangage, 1350, 1650), BORNE(gaz, 1050, 1600), 1);
    evenements_records();
    VERIFIER(!VU(DS_EVENT_FAILED) && !g.crashes);
    if (g.has_ghost) {
      double q = 0;
      for (int k = 0; k < 4; k++) q += g.ghost_attitude_wxyz[k] * g.ghost_attitude_wxyz[k];
      VERIFIER(q > 0.99 && q < 1.01);
      double d = 0;
      for (int k = 0; k < 3; k++) {
        const double v = g.ghost_position_m[k] - e.position_m[k];
        d += v * v;
      }
      ecart_max = d > ecart_max ? d : ecart_max;
      fantomes++;
    }
  }
  debut = maintenant();
  do {
    dormir(0.2), evenements_records();
    VERIFIER(api->get_game_state(s, 0, &g) == DS_OK);
  } while ((g.saved == DS_SAVED_PENDING || (attendus & ~dernier_record)) && maintenant() - debut < 5);
  if (g.saved == DS_SAVED_PENDING || dernier_record != attendus)
    printf("écriture %u, records %u pour %u attendus, raisons du dernier tour %u\n", g.saved, dernier_record, attendus, raisons_tour);
  VERIFIER(g.saved != DS_SAVED_PENDING && dernier_record == attendus);
  printf("%u tours, meilleur %.3f s, %d poses de fantôme à %.1f m² au plus\n", g.laps, 1e-9 * g.best_lap_ns, fantomes, ecart_max);
  /* Les deux vols suivent la même consigne : le fantôme reste sur le même aller-retour de 4 m. */
  VERIFIER(ecart_max < 36 && (racine || !fantomes));
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
  return g;
}

static void atelier(const char *base);
static void effacer_joueur(void);

/* Un profil fermé puis rouvert rend les mêmes temps, à la nanoseconde. */
static void profil_rouvert(const char *base, char **a) {
  char racine[] = "/tmp/essai-profil-XXXXXX", ordre[64];
  DsCatalog *c;
  DsRecord r[4], r2[4];
  VERIFIER(mkdtemp(racine) && api->open_catalog(base, &c, NULL, 0) == DS_OK);
  DsGameState g = voler_tours(c, a, NULL, 1, 0);
  VERIFIER(g.saved == DS_SAVED_NOTHING && !g.record_lap_ns && !g.has_ghost);
  VERIFIER(records(c, racine, &ALLER_RETOUR, r) == 0);

  g = voler_tours(c, a, racine, 3, TOUR | TROIS_TOURS);
  VERIFIER(g.saved == DS_SAVED_WRITTEN);
  VERIFIER(records(c, racine, &ALLER_RETOUR, r) == 1);
  VERIFIER(r[0].lap_ns == g.best_lap_ns && r[0].three_ns == g.best_three_ns && g.best_three_ns);
  VERIFIER((uint64_t)(1e9 * temps_record + 0.5) == r[0].lap_ns);
  VERIFIER(r[0].flight == DS_FLIGHT_ASSISTED && r[0].device == DS_DEVICE_RADIO && r[0].ranked && r[0].has_ghost);
  VERIFIER(r[0].unix_s > 1700000000 && r[0].unix_s <= time(NULL));
  /* Style et ambiance montrés, dans la fiche elle-même. */
  char chercher[128];
  snprintf(chercher, sizeof chercher, "grep -rqF '\"style\":\"manga\",\"look\":\"evening\"' '%s/profiles/essai/records'", racine);
  VERIFIER(system(chercher) == 0);
  /* `calme` et aucune météo : le même vol. Autres choix : aucun record. */
  DsRecordQuery q = ALLER_RETOUR;
  q.weather = NULL;
  VERIFIER(records(c, racine, &q, r2) == 1 && !memcmp(r, r2, sizeof *r));
  q.weather = "rafales";
  VERIFIER(records(c, racine, &q, r2) == 0);
  q = ALLER_RETOUR, q.damage = DS_DAMAGE_REALISTIC;
  VERIFIER(records(c, racine, &q, r2) == 0);
  q = ALLER_RETOUR, q.drone = "reference-5inch-6s";
  VERIFIER(records(c, racine, &q, r2) == 0);
  q = ALLER_RETOUR, q.map = "piece";
  VERIFIER(records(c, racine, &q, r2) == 0);
  /* Un drone composé a ses propres records. */
  atelier(base);
  DsCatalog *tout;
  char data[64];
  snprintf(data, sizeof data, "%s/joueur", joueur);
  VERIFIER(api->open_player_library(base, NULL, data, &tout, NULL, 0) == DS_OK);
  q = ALLER_RETOUR, q.drone = COMPOSE;
  VERIFIER(records(tout, racine, &q, r2) == 0 && records(tout, racine, &ALLER_RETOUR, r2) == 1);
  VERIFIER(api->close_catalog(tout) == DS_OK);
  effacer_joueur();

  /* La même carte dans la version du jeu : aucun record, et la raison. Autre drone, ou même version : rien à dire. */
  DsCatalog *jeu;
  VERIFIER(api->open_catalog(getenv("DRONE_BASE"), &jeu, NULL, 0) == DS_OK);
  VERIFIER(records(jeu, racine, &ALLER_RETOUR, r2) == 0 && autre_carte(jeu, racine, &ALLER_RETOUR) == 1);
  VERIFIER(autre_carte(c, racine, &ALLER_RETOUR) == 0);
  q = ALLER_RETOUR, q.drone = "reference-5inch-6s";
  VERIFIER(autre_carte(jeu, racine, &q) == 0 && api->close_catalog(jeu) == DS_OK);

  /* Second lancement : le record du premier est à battre dès le premier tour, fantôme compris.
     Son premier tour part du sol, bien plus lent : il ne bat rien. */
  const uint64_t avant = r[0].lap_ns, trois = r[0].three_ns;
  g = voler_tours(c, a, racine, 1, 0);
  VERIFIER(g.has_delta && fantomes > 100);
  VERIFIER(g.record_three_ns == trois);
  VERIFIER(records(c, racine, &ALLER_RETOUR, r) == 1);
  VERIFIER(r[0].lap_ns == (g.last_lap_ns < avant ? g.last_lap_ns : avant) && r[0].three_ns == trois);
  VERIFIER(g.delta_ns == (int64_t)(g.last_lap_ns - avant));

  /* La graine et l'abri de la météo séparent les records. */
  vent = 1;
  g = voler_tours(c, a, racine, 1, TOUR);
  vent = 0;
  const uint64_t graine = 77, autre = 78;
  q = ALLER_RETOUR, q.weather = "brise", q.seed = &graine, q.shelter = 0.5;
  VERIFIER(records(c, racine, &q, r) == 1 && r[0].lap_ns == g.last_lap_ns && !r[0].ranked);
  q.seed = &autre;
  VERIFIER(records(c, racine, &q, r) == 0);
  q.seed = NULL;
  VERIFIER(records(c, racine, &q, r) == 0);
  q.seed = &graine, q.shelter = 0;
  VERIFIER(records(c, racine, &q, r) == 0);
  VERIFIER(api->close_catalog(c) == DS_OK);
  snprintf(ordre, sizeof ordre, "rm -r '%s'", racine);
  VERIFIER(system(ordre) == 0);
}

/* Tout droit au-delà du bord du terrain, à 2 m de haut, puis gaz coupés. */
static void sortir(const char *base, char **a) {
  DsCatalog *c;
  DsGameState g;
  char journal[512];
  VERIFIER(api->open_catalog(base, &c, NULL, 0) == DS_OK);
  DsSeatState e = armer(c, a, NULL, "anneau-10", "contre-la-montre");
  VERIFIER(api->close_catalog(c) == DS_OK);
  snprintf(journal, sizeof journal, "%s/sorti.dsvol", a[2]);
  VERIFIER(api->start_recording(s, journal) == DS_OK);
  const double *x = e.position_m, x0 = x[0], y0 = x[1], z0 = x[2];
  double debut = maintenant(), bas = 0;
  int loin = 0, sorties = 0, tour = 0, retours = 0;
  DsEvent v[8];
  uint32_t n;
  for (double fin = 0; !fin || maintenant() < fin; dormir(0.01)) {
    VERIFIER(maintenant() - debut < 40);
    VERIFIER(api->sample(s, 0, 0, &e) == DS_OK && api->get_game_state(s, 0, &g) == DS_OK);
    loin |= x[0] - x0 > 90;
    bas = x[2] - z0 < bas ? x[2] - z0 : bas;
    tour |= g.lap_running;
    /* Après le retour, l'interrupteur reste levé : le drone doit rester désarmé. */
    double gaz = 1300 + 120 * (1.5 * (2.0 - x[2] + z0) - e.velocity_mps[2]);
    gaz = loin ? 1000 : gaz < 1050 ? 1050 : gaz > 1800 ? 1800 : gaz;
    voies(1500, x[2] - z0 > 1.5 && !loin ? 1700 : 1500, (uint16_t)gaz, 1);
    /* Deux lectures de suite, plus vite que la simulation : une seule demande. */
    for (int k = 0; k < 2; k++) {
      VERIFIER(api->poll_events(s, v, 8, &n) == DS_OK);
      for (uint32_t i = 0; i < n; i++)
        if (v[i].kind == DS_EVENT_GAME && v[i].object == DS_GAME_RESPAWN) {
          retours++;
        } else if (strstr((const char *)v[i].text, "revenu au départ")) {
          /* Après la réapparition, qui efface le message affiché ; dit aussi quoi faire. */
          VERIFIER(retours == 1 && strstr((const char *)v[i].text, "interrupteur"));
          VERIFIER(v[i].kind == DS_EVENT_PHASE && v[i].object == DS_PHASE_RESPAWNING && v[i].data[0] == DS_RETURN_FELL);
          VERIFIER(loin && tour && !sorties++);
          fin = maintenant() + 3;
        }
    }
  }
  printf("Sorti de la carte : tombé à %.1f m, revenu à %.2f m du départ\n", bas, x[0] - x0);
  VERIFIER(retours == 1 && bas < -1.5 && bas > -5);
  VERIFIER(x[0] - x0 < 0.2 && x[0] - x0 > -0.2 && x[1] - y0 < 0.2 && x[1] - y0 > -0.2 && x[2] - z0 > -0.05);
  VERIFIER(!e.armed && e.phase == DS_PHASE_FLYING && !g.lap_running && !g.laps);
  VERIFIER(api->stop_recording(s) == DS_OK);
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
}

/* Première étape réussie, puis retour au départ : l'essai compte, à part des records. */
static void lecon_volee(const char *base, char **a) {
  char racine[] = "/tmp/essai-lecon-XXXXXX", ordre[64], chemin[128];
  DsCatalog *c;
  DsGameState g;
  DsText debut_texte, texte;
  DsProgress p;
  VERIFIER(mkdtemp(racine) && api->open_catalog(base, &c, NULL, 0) == DS_OK);
  DsSeatState e = armer(c, a, racine, "terrain-ecole", "lecon-1");
  const double z0 = e.position_m[2];
  VERIFIER(api->get_game_state(s, 0, &g) == DS_OK && g.kind == DS_MODE_LESSON && g.lesson_steps == 8);
  VERIFIER(g.lesson_step == UINT32_MAX && !g.wrong_flight && !g.lesson_refused && !g.lesson_land);
  VERIFIER(api->get_game_text(s, DS_TEXT_STEP, &debut_texte) == DS_OK && strstr((char *)debut_texte.fr, "Monte"));
  VERIFIER(api->get_game_text(s, DS_TEXT_ADVICE, &texte) == DS_OK && !texte.fr[0]);
  int etapes = 0, finis = 0, gardes = 0, redemande = 0;
  for (double debut = maintenant(); !gardes || !finis; dormir(0.01)) {
    VERIFIER(maintenant() - debut < 20 && api->sample(s, 0, 0, &e) == DS_OK);
    double gaz = 1270 + 120 * (1.5 * (2.0 - e.position_m[2] + z0) - e.velocity_mps[2]);
    voies(1500, 1500, BORNE(gaz, 1050, 1600), !redemande);
    DsEvent v[8];
    uint32_t n;
    VERIFIER(api->poll_events(s, v, 8, &n) == DS_OK);
    for (uint32_t i = 0; i < n; i++) {
      if (v[i].kind == DS_EVENT_GAME && v[i].object == DS_GAME_LESSON_STEP) VERIFIER(v[i].data[0] == etapes++);
      if (v[i].kind == DS_EVENT_GAME && v[i].object == DS_GAME_LESSON_END) {
        VERIFIER(v[i].data[0] == DS_OUTCOME_RESPAWNED && !v[i].data[1]);
        finis++;
      }
      if (v[i].kind == DS_EVENT_RECORD) {
        VERIFIER(v[i].object == DS_RECORD_TRY && !v[i].data[0] && v[i].data[1] == 1 && v[i].data[2] == 1 && !v[i].data[3]);
        gardes++;
      }
    }
    if (etapes == 2 && !redemande) {
      VERIFIER(api->get_game_state(s, 0, &g) == DS_OK && g.lesson_step == 1);
      VERIFIER(api->get_game_text(s, DS_TEXT_STEP, &texte) == DS_OK && strcmp((char *)texte.fr, (char *)debut_texte.fr));
      VERIFIER(api->game_command(s, DS_COMMAND_RESTART) == DS_OK);
      redemande = 1;
    }
  }
  VERIFIER(etapes == 2 && finis == 1 && gardes == 1);
  VERIFIER(api->get_game_text(s, DS_TEXT_ADVICE, &texte) == DS_OK && texte.fr[0] && texte.en[0]);
  printf("Leçon 1 : essai arrêté, « %s »\n", texte.fr);
  DsLessonZone z;
  VERIFIER(api->get_lesson_zone(s, &z) == DS_OK && z.shape == DS_SHAPE_NONE);
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
  VERIFIER(api->progress_get(c, racine, "essai", "lecon-1", DS_DEVICE_RADIO, &p, NULL, 0) == DS_OK);
  VERIFIER(!p.successes && p.tries == 1 && p.total == 1 && !p.done);
  VERIFIER(api->progress_get(c, racine, "essai", "lecon-1", DS_DEVICE_GAMEPAD, &p, NULL, 0) == DS_OK && !p.total);
  VERIFIER(api->progress_get(c, racine, "essai", "lecon-2", DS_DEVICE_RADIO, &p, NULL, 0) == DS_OK && !p.total);
  /* La bulle de la leçon 2, à 5 m au nord du départ. */
  e = armer(c, a, NULL, "terrain-ecole", "lecon-2");
  VERIFIER(api->get_lesson_zone(s, &z) == DS_OK && z.shape == DS_SHAPE_SPHERE && z.half_m[0] == 1);
  const double loin[2] = {z.center_m[0] - e.position_m[0], z.center_m[1] - e.position_m[1] - 5};
  VERIFIER(loin[0] * loin[0] + loin[1] * loin[1] < 0.01);
  /* Cette leçon ne parle de personne. */
  VERIFIER(api->get_lesson_person(s, &z) == DS_OK && z.shape == DS_SHAPE_NONE);
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
  /* La personne de « un pour un » : un point au sol, 37,5 m à l'ouest et 40 m au nord du départ. */
  e = armer(c, a, NULL, "terrain-ecole", "a2-un-pour-un");
  VERIFIER(api->get_lesson_person(s, &z) == DS_OK && z.shape == DS_SHAPE_BOX && z.half_m[0] == 0 && z.half_m[2] == 0);
  const double ou[3] = {z.center_m[0] - e.position_m[0] + 37.5, z.center_m[1] - e.position_m[1] - 40, z.center_m[2]};
  VERIFIER(ou[0] * ou[0] + ou[1] * ou[1] < 0.01 && ou[2] - e.position_m[2] < 0.5 && e.position_m[2] - ou[2] < 0.5);
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
  snprintf(chemin, sizeof chemin, "%s/profiles/essai/records", racine);
  VERIFIER(rmdir(chemin) == 0); /* vide : aucun record */
  VERIFIER(api->close_catalog(c) == DS_OK);
  snprintf(ordre, sizeof ordre, "rm -r '%s'", racine);
  VERIFIER(system(ordre) == 0);
}

static uint32_t course_vue[4]; /* DS_RACE_* vus, par place */
/* Un échec de la course dit où elle en était. */
static int etat_course(void) {
  DsRace r;
  DsSeatState e;
  DsStats m;
  char raisons[256] = "";
  if (api->get_race(s, 0, &r) != DS_OK || api->sample(s, 0, 0, &e) != DS_OK || api->get_stats(s, &m) != DS_OK) return 0;
  api->arming_reasons(e.arming_blocks, raisons, sizeof raisons);
  fprintf(stderr, "Course : phase %u, décompte %u. Joueur : phase %u, pas %llu, entendu %u, armé %u, refus « %s »\n", r.phase,
          r.countdown_s, e.phase, (unsigned long long)e.step, e.has_report, e.armed, raisons);
  fprintf(stderr, "Betaflight : silence %llu ms au pire ; %llu pas en retard, %llu ralentissements\n",
          (unsigned long long)m.max_gap_steps, (unsigned long long)m.late_steps, (unsigned long long)m.slowdowns);
  for (uint32_t k = 0; k < r.seat_count; k++)
    fprintf(stderr, "  place %u : état %u, visible %u, en retard %u, vu %x\n", k, r.seats[k].state, r.seats[k].shown,
            r.seats[k].late, course_vue[k]);
  return 0;
}
static void evenements_course(void) {
  DsEvent e[8];
  uint32_t n;
  do {
    VERIFIER(api->poll_events(s, e, 8, &n) == DS_OK);
    for (uint32_t i = 0; i < n; i++) {
      if (e[i].kind == DS_EVENT_FAILED) fprintf(stderr, "Vol arrêté : %s\n", e[i].text);
      VERIFIER(e[i].kind != DS_EVENT_FAILED || etat_course());
      if (e[i].kind == DS_EVENT_GAME) jeu |= 1u << e[i].object;
      if (e[i].kind != DS_EVENT_RACE) continue;
      VERIFIER(e[i].seat < 4 && e[i].text[0]);
      course_vue[e[i].seat] |= 1u << e[i].object;
      printf("  place %u : %s\n", e[i].seat, e[i].text);
    }
  } while (n == 8);
}
#define COURSE(place, quoi) (course_vue[place] >> (quoi) & 1)

/* Suit la course jusqu'à `fini`, manches tenus. */
#define SUIVRE(limite, gaz, arme, fini)                                                            \
  for (double t0 = maintenant(); evenements_course(), api->get_race(s, 0, &r) == DS_OK && !(fini); dormir(0.01)) { \
    VERIFIER(maintenant() - t0 < (limite) || etat_course());                                       \
    voies(1500, 1500, gaz, arme);                                                                  \
  }

/* Un joueur resté au sol contre deux adversaires : faux départ, signal, pause, panne, fermeture. */
static void course(const char *base, char **a) {
  DsCatalog *c;
  DsRace r, r2;
  char dossiers[2][512], profil[512], ordre[1200];
  VERIFIER(api->open_catalog(base, &c, NULL, 0) == DS_OK && api->create(NULL, &s) == DS_OK);
  VERIFIER(api->choose_vehicle(s, 0, c, "5inch-6s") == DS_OK);
  charger_du_catalogue(c, "anneau-10");
  VERIFIER(api->load_mode(s, c, "course-ordinateur") == DS_OK);
  snprintf(profil, sizeof profil, "%s/profil-course", a[2]);
  VERIFIER(api->open_profile(s, profil, "essai") == DS_OK);
  for (int k = 0; k < 2; k++) {
    snprintf(dossiers[k], sizeof dossiers[k], "%s/rival-%d", a[2], k + 1);
    DsOpponent un = {getenv("DRONE_PILOTE"), base, "anneau-10", dossiers[k], 5 + k, k ? DS_LEVEL_BEGINNER : DS_LEVEL_GOOD, 0};
    VERIFIER(api->add_opponent(s, c, &un) == DS_OK);
  }
  const uint64_t graine = 7;
  VERIFIER(api->load_weather(s, c, "brise", &graine, 0) == DS_OK);
  VERIFIER(api->close_catalog(c) == DS_OK && api->set_input_source(s, 0, DS_INPUT_CALLER) == DS_OK);
  voies(1500, 1500, 1000, 0);
  VERIFIER(api->start(s, a[0], NULL, a[2], 1) == DS_OK);
  VERIFIER(api->set_weather(s, NULL, 0, NULL, 0) == DS_ERROR_STATE);
  jeu = 0;
  SUIVRE(25, 1000, 0, r.phase == DS_RACE_COUNTDOWN);
  /* Le vent repart de zéro avec le décompte, comme chez les adversaires. */
  dormir(0.3), evenements_course();
  DsSeatState ici;
  VERIFIER(api->sample(s, 0, 0, &ici) == DS_OK);
  printf("Vent relancé depuis %.2f s, vol depuis %.2f s\n", ici.weather_time_s, ici.time_s);
  VERIFIER(ici.weather_time_s < 1 && ici.time_s > 2);
  VERIFIER(api->get_race(s, 0, &r) == DS_OK);
  VERIFIER(r.seat_count == 3 && r.laps == 3 && r.countdown_s >= 2 && !r.time_ns && r.seats[1].shown && !r.seats[3].shown);
  VERIFIER(r.seats[1].level == DS_LEVEL_GOOD && r.seats[2].level == DS_LEVEL_BEGINNER);
  /* Gaz pendant le décompte. */
  SUIVRE(3, 1000, 1, JEU(DS_GAME_ARMED));
  SUIVRE(3, 1500, 1, COURSE(0, DS_RACE_FALSE_START));
  VERIFIER(r.phase == DS_RACE_WAITING);
  /* Le jeu écarte à 10 s un adversaire pas prêt : attendre plus que lui [Mesuré : 10,4 s au plus]. */
  SUIVRE(25, 1000, 0, r.phase == DS_RACE_COUNTDOWN);
  VERIFIER(JEU(DS_GAME_RESPAWN));
  SUIVRE(6, 1000, 0, r.phase == DS_RACE_RUNNING);
  VERIFIER(COURSE(0, DS_RACE_SIGNAL) && !COURSE(0, DS_RACE_PENALTY));
  /* Les deux partent, et passent devant le joueur resté au sol. Un bon tour dure 18 à 19 s [Mesuré]. */
  SUIVRE(30, 1000, 0, r.seats[1].laps == 1);
  VERIFIER(r.seats[1].rank == 1 && r.seats[2].rank == 2 && r.seats[0].rank == 3 && !r.seats[1].has_gap);
  const double *v = r.seats[1].velocity_mps, *q = r.seats[1].attitude_wxyz;
  double vite = v[0] * v[0] + v[1] * v[1], unite = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
  printf("Un tour en %.2f s, bon adversaire à %.1f m²/s²\n", 1e-9 * r.time_ns, vite);
  VERIFIER(vite > 9 && unite > 0.99 && unite < 1.01);
  VERIFIER(api->set_paused(s, 1) == DS_OK);
  dormir(0.2), evenements_course();
  VERIFIER(api->get_race(s, 0, &r) == DS_OK);
  dormir(1), evenements_course();
  VERIFIER(api->get_race(s, 0, &r2) == DS_OK && r2.time_ns == r.time_ns && r2.seats[1].shown);
  for (int k = 0; k < 3; k++) {
    const double d = r2.seats[1].position_m[k] - r.seats[1].position_m[k];
    VERIFIER(d < 0.01 && d > -0.01);
  }
  VERIFIER(api->set_paused(s, 0) == DS_OK);
  /* Les crochets : la commande ne se trouve pas elle-même. */
  snprintf(ordre, sizeof ordre, "pkill -KILL -f -- '--dossier %s/[r]ival-2'", a[2]);
  VERIFIER(system(ordre) == 0);
  SUIVRE(3, 1000, 0, COURSE(2, DS_RACE_OUT));
  VERIFIER(r.seats[2].state == DS_SEAT_OUT && !r.seats[2].shown && r.seats[1].state == DS_SEAT_RACING);
  VERIFIER(!COURSE(0, DS_RACE_LATE) && !COURSE(1, DS_RACE_LATE));
  double debut = maintenant();
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
  printf("Course fermée en %.0f ms\n", 1e3 * (maintenant() - debut));
  VERIFIER(maintenant() - debut < 3 && access(profil, F_OK) != 0);
  snprintf(ordre, sizeof ordre, "pgrep -f -- '--dossier %s/[r]ival-'", a[2]);
  VERIFIER(system(ordre) != 0);
}

static uint32_t duel_vu[2]; /* DS_DUEL_* vus, par place */
static char duel_dit[256];
static double duel_raison = -1; /* DS_REFUSED_* */
static void evenements_duel(void) {
  DsEvent e[8];
  uint32_t n;
  do {
    VERIFIER(api->poll_events(s, e, 8, &n) == DS_OK);
    for (uint32_t i = 0; i < n; i++) {
      if (e[i].kind == DS_EVENT_FAILED) fprintf(stderr, "Vol arrêté : %s\n", e[i].text);
      VERIFIER(e[i].kind != DS_EVENT_FAILED);
      if (e[i].kind != DS_EVENT_DUEL) continue;
      VERIFIER(e[i].seat < 2);
      duel_vu[e[i].seat] |= 1u << e[i].object;
      if (e[i].object == DS_DUEL_REFUSED) duel_raison = e[i].data[0];
      if (e[i].text[0]) snprintf(duel_dit, sizeof duel_dit, "%s", (const char *)e[i].text);
      printf("  place %u : %s\n", e[i].seat, e[i].text);
    }
  } while (n == 8);
}
#define DUEL(place, quoi) (duel_vu[place] >> (quoi) & 1)

static void preparer_duel(const char *base, char **a, const char *programme) {
  DsCatalog *c;
  char dossier[512];
  snprintf(dossier, sizeof dossier, "%s/rival-duel", a[2]);
  DsOpponent un = {programme, base, "arene-duel", dossier, 3, DS_LEVEL_GOOD, DS_CONE_BEGINNER};
  VERIFIER(api->open_catalog(base, &c, NULL, 0) == DS_OK && api->create(NULL, &s) == DS_OK);
  VERIFIER(api->choose_vehicle(s, 0, c, "5inch-6s") == DS_OK);
  charger_du_catalogue(c, "arene-duel");
  VERIFIER(api->load_mode(s, c, "duel-ordinateur") == DS_OK && api->add_opponent(s, c, &un) == DS_OK);
  VERIFIER(api->set_damage(s, DS_DAMAGE_REALISTIC) == DS_OK);
  VERIFIER(api->close_catalog(c) == DS_OK && api->set_input_source(s, 0, DS_INPUT_CALLER) == DS_OK);
  voies(1500, 1500, 1000, 0);
}
static void ouvrir_duel(const char *base, char **a, const char *programme) {
  preparer_duel(base, a, programme);
  VERIFIER(api->start(s, a[0], NULL, a[2], 1) == DS_OK);
  memset(duel_vu, 0, sizeof duel_vu);
}

/* Suit le duel jusqu'à `fini`, une image sur soixante par seconde. */
#define SUIVRE_DUEL(limite, fini)                                                                  \
  for (double t0 = maintenant(); evenements_duel(), api->get_duel(s, 0, &d) == DS_OK && !(fini); dormir(0.0167)) { \
    VERIFIER(maintenant() - t0 < (limite));                                                        \
    voies(1500, 1500, 1000, 0);                                                                    \
  }

/* Ce programme lancé à la place de l'adversaire : immobile 10 m au-dessus du joueur, il vise droit vers le bas,
   cent fois par seconde. Le vrai met de 1 s à 3 min pour trouver un joueur resté au sol [Mesuré]. */
static int reciter(void) {
  setvbuf(stdout, NULL, _IOLBF, 0);
  for (puts("PILOTE 2"); !ferror(stdout); dormir(0.01)) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    /* L'axe du tir monte de 10 degrés dans le drone. RECITER=2 : il ne vise rien. */
    const char *tourne = *getenv("RECITER") == '2' ? "1 0 0 0" : "0 0.766044 0 0.642788";
    printf("POSE %lld%09ld 7 22 10 %s\n", (long long)t.tv_sec, t.tv_nsec, tourne);
    puts("ETAT 0 1 0 0 0 1 0 0 0 0");
  }
  return 0;
}

static void ouvrir_recite(const char *base, char **a, int role) {
  char moi[512] = "", recite[512];
  VERIFIER(readlink("/proc/self/exe", moi, sizeof moi - 1) > 0);
  snprintf(recite, sizeof recite, "%s/recite.sh", a[2]);
  mkdir(a[2], 0755); /* le vol le crée, mais plus tard */
  FILE *f = fopen(recite, "w");
  VERIFIER(f && fprintf(f, "#!/bin/sh\nRECITER=%d exec '%s' \"$@\"\n", role, moi) > 0 && fclose(f) == 0 && chmod(recite, 0755) == 0);
  ouvrir_duel(base, a, recite);
}

/* Un joueur resté au sol, que personne ne vise : prévenu, il perd un point qui n'est pas une touche. La pause
   arrête ce compte. */
static void duel_pose(const char *base, char **a) {
  DsDuel d, d2;
  ouvrir_recite(base, a, 2);
  SUIVRE_DUEL(45, d.seats[0].idle_ns);
  VERIFIER(d.seats[0].idle_ns <= 5000000000 && d.seats[0].idle_ns > 4500000000 && !d.seats[0].is_protected);
  VERIFIER(api->set_paused(s, 1) == DS_OK);
  dormir(0.3), evenements_duel();
  VERIFIER(api->get_duel(s, 0, &d) == DS_OK);
  dormir(1), evenements_duel();
  VERIFIER(api->get_duel(s, 0, &d2) == DS_OK && d2.seats[0].idle_ns == d.seats[0].idle_ns && api->set_paused(s, 0) == DS_OK);
  SUIVRE_DUEL(8, DUEL(0, DS_DUEL_IDLE));
  VERIFIER(d.seats[1].idle_points == 1 && d.seats[1].points == 1 && !d.seats[1].score && !DUEL(0, DS_DUEL_HIT));
  VERIFIER(!d.seats[0].points && !d.seats[1].idle_ns && !DUEL(1, DS_DUEL_IDLE) && d.seats[0].idle_ns);
  VERIFIER(d.result == DS_RESULT_NONE && api->destroy(s) == DS_OK);
  s = NULL;
}

/* Un joueur resté au sol : il est touché, la pause tient, puis l'autre tombe en panne. */
static void duel(const char *base, char **a) {
  DsDuel d, d2;
  DsSeatState ici;
  char ordre[1200];
  ouvrir_recite(base, a, 1);
  SUIVRE_DUEL(25, d.seats[1].shown);
  VERIFIER(d.result == DS_RESULT_NONE && d.level == DS_LEVEL_GOOD && d.cone == DS_CONE_BEGINNER && d.touches == 5);
  VERIFIER(d.seats[0].is_protected && !d.seats[0].shown && d.stands[1].radius_m == 1);
  VERIFIER(d.cone_in_image > 0.02 && d.cone_in_image < 0.2);
  VERIFIER(api->sample(s, 0, 0, &ici) == DS_OK && ici.position_m[0] > 6 && ici.position_m[0] < 8);
  refuse_mode(api->game_command(s, DS_COMMAND_RESTART), DS_ERROR_STATE, "après une chute");
  refuse_mode(api->reset(s, 0), DS_ERROR_STATE, "après une chute");
  refuse_mode(api->repair(s, 0), DS_ERROR_STATE, "duel");
  /* Ni réparation de terrain ni drone retourné à la main : le duel a ses stands et ses règles. */
  refuse_mode(api->mend(s, 0), DS_ERROR_STATE, "duel");
  refuse_mode(api->upright(s, 0), DS_ERROR_STATE, "duel");
  refuse_mode(api->relaunch(s, 0), DS_ERROR_STATE, "duel");
  refuse_mode(api->set_damage(s, DS_DAMAGE_OFF), DS_ERROR_STATE, "duel");
  VERIFIER(api->set_weather(s, NULL, 0, NULL, 0) == DS_ERROR_STATE);
  SUIVRE_DUEL(30, DUEL(0, DS_DUEL_HIT));
  uint32_t brides = 0;
  for (int k = 0; k < 4; k++) brides += d.seats[0].rotor_hits[k];
  VERIFIER(d.seats[1].score == 1 && brides == 1 && d.seats[0].shot && d.seats[1].reload > 0.8 && !d.seats[0].score);
  VERIFIER(d.seats[0].shot_bearing_rad >= -3.15 && d.seats[0].shot_bearing_rad <= 3.15);
  VERIFIER(api->set_paused(s, 1) == DS_OK);
  dormir(0.3), evenements_duel();
  VERIFIER(api->get_duel(s, 0, &d) == DS_OK);
  dormir(1), evenements_duel();
  VERIFIER(api->get_duel(s, 0, &d2) == DS_OK && d2.left_ns == d.left_ns && d2.seats[1].reload == d.seats[1].reload);
  VERIFIER(api->set_paused(s, 0) == DS_OK);
  snprintf(ordre, sizeof ordre, "pkill -KILL -f -- '--dossier %s/[r]ival-duel'", a[2]);
  VERIFIER(system(ordre) == 0);
  SUIVRE_DUEL(5, d.result);
  VERIFIER(d.result == DS_RESULT_NO_RESULT && DUEL(0, DS_DUEL_OVER) && !d.seats[1].shown && strstr(duel_dit, "sans résultat"));
  /* Le vol libre continue : le joueur peut repartir. */
  VERIFIER(api->reset(s, 0) == DS_OK && api->repair(s, 0) != DS_ERROR_STATE);
  dormir(0.5);
  VERIFIER(api->sample(s, 0, 0, &ici) == DS_OK && ici.running);
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
}

/* Tombé puis interrupteur baissé : le joueur repart, sans autre demande. Fermé ensuite en plein duel : ni
   l'adversaire, ni son Betaflight ne restent. */
static void duel_quitte(const char *base, char **a) {
  DsDuel d;
  DsSeatState ici;
  char ordre[1200];
  ouvrir_duel(base, a, getenv("DRONE_PILOTE"));
  SUIVRE_DUEL(25, d.seats[1].shown);
  double t0 = maintenant();
  for (; api->sample(s, 0, 0, &ici) == DS_OK && !ici.armed; dormir(0.02)) {
    VERIFIER(maintenant() - t0 < 20);
    voies(1500, 1500, 1000, ici.has_report && !ici.arming_blocks);
    evenements_duel();
  }
  /* Monter assez longtemps pour ne plus être protégé, puis tout couper. */
  for (t0 = maintenant(); maintenant() - t0 < 3; dormir(0.02)) voies(1500, 1500, 1450, 1), evenements_duel();
  VERIFIER(api->get_duel(s, 0, &d) == DS_OK && !d.seats[0].is_protected && !DUEL(0, DS_DUEL_RESPAWN));
  SUIVRE_DUEL(20, DUEL(0, DS_DUEL_RESPAWN));
  VERIFIER(d.seats[0].respawns == 1);
  /* Les nôtres : ceux qui travaillent dans le dossier de cet essai. */
  snprintf(ordre, sizeof ordre, "pgrep -f -- '--dossier %s/[r]ival-duel' || for p in $(pgrep -x betaflight_SITL); do readlink /proc/$p/cwd; done | grep '^%s'", a[2], a[2]);
  VERIFIER(d.result == DS_RESULT_NONE && system(ordre) == 0);
  double debut = maintenant();
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
  printf("Duel quitté en %.0f ms\n", 1e3 * (maintenant() - debut));
  VERIFIER(maintenant() - debut < 3 && system(ordre) != 0);
}

/* Un programme adverse qui s'arrête aussitôt : une phrase au joueur, et il vole. */
static void duel_sans_adversaire(const char *base, char **a) {
  DsDuel d;
  DsSeatState ici, apres;
  char panne[512];
  snprintf(panne, sizeof panne, "%s/panne.sh", a[2]);
  mkdir(a[2], 0755); /* le vol le crée, mais plus tard */
  FILE *f = fopen(panne, "w");
  VERIFIER(f && fputs("#!/bin/sh\nexit 1\n", f) >= 0 && fclose(f) == 0 && chmod(panne, 0755) == 0);
  ouvrir_duel(base, a, panne);
  SUIVRE_DUEL(5, d.result);
  VERIFIER(d.result == DS_RESULT_REFUSED && DUEL(0, DS_DUEL_REFUSED) && !DUEL(0, DS_DUEL_OVER) && duel_raison == DS_REFUSED_RIVAL);
  VERIFIER(strcmp(duel_dit, "Duel indisponible : l'adversaire n'a pas démarré") == 0);
  dormir(3);
  VERIFIER(api->sample(s, 0, 0, &ici) == DS_OK);
  dormir(1);
  VERIFIER(api->sample(s, 0, 0, &apres) == DS_OK && apres.running && apres.time_s > ici.time_s + 0.8);
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
}

/* Part sur ce monde, ou sur Terre s'il est nul, à côté des réglages de la Terre, jusqu'à la réponse de Betaflight. `refaire` : reprend
 * d'abord le préréglage du monde. */
static DsSeatState partir(const DsCatalog *c, const char *monde, int refaire, char **a) {
  DsSeatState e;
  VERIFIER(api->create(NULL, &s) == DS_OK);
  VERIFIER((monde ? api->load_world(s, c, monde) : api->choose_vehicle(s, 0, c, "5inch-6s")) == DS_OK);
  charger("");
  VERIFIER(api->load_mode(s, c, "vol-libre") == DS_OK);
  VERIFIER(api->set_input_source(s, 0, DS_INPUT_CALLER) == DS_OK);
  voies(1500, 1500, 1000, 0);
  VERIFIER(!refaire || api->reset_world_settings(s) == DS_OK);
  VERIFIER(api->start(s, a[0], NULL, a[2], 1) == DS_OK);
  VERIFIER(api->load_world(s, c, "mars") == DS_ERROR_STATE && api->load_world(s, NULL, NULL) == DS_ERROR_STATE);
  double debut = maintenant();
  do {
    dormir(0.002), evenements();
    VERIFIER(api->sample(s, 0, 0.0, &e) == DS_OK);
    VERIFIER(maintenant() - debut < 25 && !VU(DS_EVENT_FAILED));
  } while (e.phase != DS_PHASE_FLYING);
  return e;
}

/* Vrai Betaflight. Lune : le drone tombe de 10 m. Titan : gaz en bas, batterie pleine, il ne monte pas,
 * ce que seul le préréglage permet ; et les réglages de la Terre restent les mêmes octets. */
static void mondes_voles(const char *base, char **a) {
  DsCatalog *c;
  DsSeatState e;
  char ordre[1024];
  VERIFIER(api->open_catalog(base, &c, NULL, 0) == DS_OK);
  /* Un premier départ écrit les réglages de la Terre. */
  partir(c, NULL, 0, a);
  VERIFIER(api->destroy(s) == DS_OK);
  snprintf(ordre, sizeof ordre, "cp '%s/eeprom.bin' '%s/terre.bin'", a[2], a[2]);
  VERIFIER(system(ordre) == 0);

  e = partir(c, "lune", 0, a);
  VERIFIER(e.position_m[2] > 9.5 && e.position_m[2] < 10.2);
  double depart = e.time_s, vitesse = 0, duree = 0;
  while (!VU(DS_EVENT_IMPACT)) {
    VERIFIER(api->sample(s, 0, 0.0, &e) == DS_OK && e.time_s - depart < 6);
    if (-e.velocity_mps[2] > vitesse) vitesse = -e.velocity_mps[2], duree = e.time_s - depart;
    evenements(), dormir(0.002);
  }
  printf("Lune : tombé en %.2f s, arrivé à %.2f m/s\n", duree, vitesse);
  VERIFIER(duree > 3.3 && duree < 3.7 && vitesse > 5.5 && vitesse < 5.8);
  VERIFIER(VU(DS_EVENT_WORLD)); /* « Pas d'air », en vol */
  VERIFIER(api->destroy(s) == DS_OK);
  vus = 0;

  e = partir(c, "titan", 0, a);
  for (double debut = maintenant(); !e.has_report || e.arming_blocks; dormir(0.02), evenements()) {
    VERIFIER(maintenant() - debut < 25 && api->sample(s, 0, 0.0, &e) == DS_OK);
  }
  double sol = e.position_m[2], haut = 0, regime = 0;
  voies(1500, 1500, 1000, 1);
  for (double debut = maintenant(); maintenant() - debut < 5; dormir(0.02), evenements()) {
    VERIFIER(api->sample(s, 0, 0.0, &e) == DS_OK);
    if (e.position_m[2] - sol > haut) haut = e.position_m[2] - sol;
    if (e.rotor_rad_s[0] > regime) regime = e.rotor_rad_s[0];
  }
  printf("Titan : gaz en bas, monté de %.4f m, %.0f rad/s\n", haut, regime);
  VERIFIER(e.armed && regime > 50 && haut < 0.05 && !VU(DS_EVENT_WORLD));
  VERIFIER(api->destroy(s) == DS_OK);

  /* Le préréglage de Titan a changé depuis : dossier intact, refait ; réglé par le joueur, gardé et dit ;
   * refait enfin sur demande. */
  const struct { const char *avant, *apres; int refaire; uint32_t dit; } cas[] = {
    {"sed -i '1s/.*/ancien/' prereglage.txt", "! grep -q ancien prereglage.txt", 0, 0},
    {"sed -i 's/.*/ancien/' prereglage.txt && cp eeprom.bin a-moi.bin", "grep -q ancien prereglage.txt && cmp eeprom.bin a-moi.bin", 0, 1},
    {"true", "! grep -q ancien prereglage.txt", 1, 0},
  };
  for (int k = 0; k < 3; k++) {
    snprintf(ordre, sizeof ordre, "cd '%s/titan' && %s", a[2], cas[k].avant);
    VERIFIER(system(ordre) == 0);
    partir(c, "titan", cas[k].refaire, a);
    VERIFIER(VU(DS_EVENT_WORLD) == cas[k].dit && api->destroy(s) == DS_OK);
    snprintf(ordre, sizeof ordre, "cd '%s/titan' && %s", a[2], cas[k].apres);
    VERIFIER(system(ordre) == 0);
  }

  /* Drone martien en vol dans l'air de Mars : celui de la Terre est refusé, et rien ne change. */
  const DsEnvironment mars = {3.73, 0.017, 233.1, 1.0, 1.0, {0, 0, 0}}, terre = {9.80665, 1.225, 340.0, 1.0, 1.0, {0, 0, 0}};
  DsWeather w;
  VERIFIER(api->create(NULL, &s) == DS_OK && api->set_environment(s, &mars) == DS_OK);
  VERIFIER(api->choose_vehicle(s, 0, c, "mars-5kg") == DS_OK && api->load_weather(s, c, "calme", NULL, 0) == DS_OK);
  charger("");
  VERIFIER(api->set_input_source(s, 0, DS_INPUT_CALLER) == DS_OK);
  voies(1500, 1500, 1000, 0);
  snprintf(ordre, sizeof ordre, "%s/drone-martien", a[2]);
  VERIFIER(api->start(s, a[0], NULL, ordre, 1) == DS_OK);
  double debut = maintenant();
  do {
    dormir(0.002), evenements();
    VERIFIER(api->sample(s, 0, 0.0, &e) == DS_OK && maintenant() - debut < 25 && !VU(DS_EVENT_FAILED));
  } while (e.phase != DS_PHASE_FLYING);
  refuse_monde(api->set_environment(s, &terre), DS_ERROR_AIR, "fait pour un air de 0.017");
  VERIFIER(api->get_weather(s, &w) == DS_OK && w.rho == 0.017);
  VERIFIER(api->destroy(s) == DS_OK && api->close_catalog(c) == DS_OK);
  s = NULL;
  snprintf(ordre, sizeof ordre, "cd '%s' && cmp eeprom.bin terre.bin && test -s titan/eeprom.bin && test -s lune/eeprom.bin", a[2]);
  VERIFIER(system(ordre) == 0);
}

static const char *fiche; /* physics.toml du 5 pouces */
static void cycles(const char *base, char **a) {
  (void)base;
  size_t n;
  char *toml = lire(fiche, &n);
  double pire = 0;
  for (int k = 0; k < 20; k++) {
    ouvrir(toml, n);
    VERIFIER(api->start(s, a[0], a[1], a[2], 1) == DS_OK);
    dormir(0.05 * k); /* fermeture à tout moment du démarrage */
    double debut = maintenant();
    VERIFIER(api->destroy(s) == DS_OK);
    s = NULL;
    double d = maintenant() - debut;
    pire = d > pire ? d : pire;
  }
  printf("20 cycles, fermeture la plus longue : %.0f ms\n", 1e3 * pire);
  VERIFIER(pire < 3);
  /* Seulement les nôtres : ceux qui travaillent dans le dossier de l'essai. */
  char c[1024];
  snprintf(c, sizeof c, "for p in $(pgrep -x betaflight_SITL); do readlink /proc/$p/cwd; done | grep -q '^%s'", a[2]);
  VERIFIER(system(c) != 0);
  free(toml);
}

/* Prise reliée à ce port ; un refus rend -1. En UDP, un premier paquet vide fait dire au système que personne n'écoute. */
static int joindre(int genre, const char *adresse, int port) {
  struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons((uint16_t)port)};
  struct timeval attente = {.tv_sec = 1};
  int f = socket(AF_INET, genre, 0);
  VERIFIER(f >= 0 && inet_pton(AF_INET, adresse, &a.sin_addr) == 1);
  setsockopt(f, SOL_SOCKET, SO_RCVTIMEO, &attente, sizeof attente);
  int refus = connect(f, (struct sockaddr *)&a, sizeof a);
  if (!refus && genre == SOCK_DGRAM) {
    char c;
    refus = send(f, "", 0, 0) || (recv(f, &c, 1, 0) < 0 && errno == ECONNREFUSED);
  }
  return refus ? close(f), -1 : f;
}

/* Établi : un ordre MSP, comme le logiciel Betaflight. */
static void ordonner(int f, uint8_t ordre, const char *texte) {
  uint8_t m[64] = {'$', 'M', '<', (uint8_t)strlen(texte), ordre}, n = 5, somme = (uint8_t)(m[3] ^ ordre);
  for (; *texte; somme ^= (uint8_t)*texte++) m[n++] = (uint8_t)*texte;
  m[n++] = somme;
  VERIFIER(send(f, m, n, 0) == n);
  VERIFIER(ordre == 68 || recv(f, m, sizeof m, 0) > 0);
}

static void au_sol(void) {
  DsSeatState e;
  double debut = maintenant();
  do {
    dormir(0.02), evenements();
    VERIFIER(api->sample(s, 0, 0.0, &e) == DS_OK && maintenant() - debut < 25 && !VU(DS_EVENT_FAILED));
  } while (e.phase != DS_PHASE_FLYING || !e.has_report || e.arming_blocks);
}

/* Ports de Betaflight joignables par cette adresse, un bit par port, dans l'ordre 5761, 5762, 9003, 9004. */
static int joignables(const char *adresse) {
  static const int PORTS[][2] = {{SOCK_STREAM, 5761}, {SOCK_STREAM, 5762}, {SOCK_DGRAM, 9003}, {SOCK_DGRAM, 9004}};
  int vu = 0;
  for (int k = 0; k < 4; k++) {
    int f = joindre(PORTS[k][0], adresse, PORTS[k][1]);
    if (f >= 0) vu |= 1 << k, close(f);
  }
  printf("Par %s : %d%d%d%d\n", adresse, vu & 1, vu >> 1 & 1, vu >> 2 & 1, vu >> 3);
  return vu;
}

/* Ports de Betaflight ouverts chez nous, lus sans s'y connecter : cela pourrait le gêner à son départ. */
static int ports_ecoutes(void) {
  static const char *const FICHIERS[] = {"/proc/net/tcp", "/proc/net/udp"};
  int vu = 0;
  for (int k = 0; k < 2; k++) {
    char ligne[256];
    unsigned port, etat;
    FILE *f = fopen(FICHIERS[k], "r");
    VERIFIER(f);
    while (fgets(ligne, sizeof ligne, f)) {
      if (sscanf(ligne, " %*u: %*8x:%x %*8x:%*x %x", &port, &etat) != 2) continue;
      if (k == 0 && etat == 0x0A) vu |= (port == 5761) | (port == 5762) << 1;
      if (k == 1) vu |= (port == 9003) << 2 | (port == 9004) << 3;
    }
    fclose(f);
  }
  return vu;
}

/* Première question de Betaflight Configurator : la version. */
static int configurator_repond(void) {
  char r[3] = "";
  int f = joindre(SOCK_STREAM, "127.0.0.1", 5761);
  if (f < 0) return 0;
  int oui = send(f, "$M<\0\1\1", 6, 0) == 6 && recv(f, r, 3, MSG_WAITALL) == 3 && !memcmp(r, "$M>", 3);
  return close(f), oui;
}

/* Vol du joueur, jusqu'à ce que Betaflight réponde au jeu. */
static void voler_ici(char **a) {
  size_t n;
  char *toml = lire(fiche, &n);
  DsSeatState e;
  ouvrir(toml, n);
  free(toml);
  VERIFIER(api->start(s, a[0], a[1], a[2], 1) == DS_OK);
  const double depart = maintenant();
  do {
    dormir(0.02), evenements();
    VERIFIER(api->sample(s, 0, 0.0, &e) == DS_OK && maintenant() - depart < 25 && !VU(DS_EVENT_FAILED));
  } while (e.phase != DS_PHASE_FLYING || !e.has_report);
}

/* 192.0.2.1, donnée par scripts/isoler.sh, tient lieu d'adresse sur le réseau local. */
#define RESEAU_LOCAL "192.0.2.1"

/* Pendant un vol, personne ne joint Betaflight : son logiciel attend l'établi. */
static void ports(const char *base, char **a) {
  (void)base;
  voler_ici(a);
  VERIFIER(joignables(RESEAU_LOCAL) == 0 && joignables("127.0.0.2") == 0);
  VERIFIER(joignables("127.0.0.1") == 0 && !VU(DS_EVENT_NETWORK));
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
  VERIFIER(joignables("127.0.0.1") == 0);
}

/* USB branché, batterie débranchée : armé, gaz hauts, rien ne tourne ; une sauvegarde est gardée. */
static void etabli(const char *base, char **a) {
  DsCatalog *c;
  DsBench b;
  DsSeatState e;
  VERIFIER(api->open_catalog(base, &c, NULL, 0) == DS_OK && api->create(NULL, &s) == DS_OK);
  VERIFIER(api->choose_vehicle(s, 0, c, "5inch-6s") == DS_OK && api->get_bench(s, &b) == DS_ERROR_STATE);
  VERIFIER(api->set_bench(s, 1) == DS_OK && api->get_bench(s, &b) == DS_ERROR_STATE);
  charger(PARCOURS);
  VERIFIER(api->load_mode(s, c, "contre-la-montre") == DS_OK);
  VERIFIER(api->start(s, a[0], NULL, a[2], 1) == DS_ERROR_STATE);
  VERIFIER(api->destroy(s) == DS_OK && api->create(NULL, &s) == DS_OK);
  VERIFIER(api->choose_vehicle(s, 0, c, "5inch-6s") == DS_OK && api->set_bench(s, 1) == DS_OK);
  VERIFIER(api->set_input_source(s, 0, DS_INPUT_CALLER) == DS_OK);
  voies(1500, 1500, 1000, 0);
  VERIFIER(api->start(s, a[0], NULL, a[2], 1) == DS_OK && api->set_bench(s, 0) == DS_ERROR_STATE);
  au_sol();
  VERIFIER(api->get_bench(s, &b) == DS_OK && b.app == DS_APP_FREE);
  voies(1500, 1500, 1000, 1);
  dormir(0.7);
  voies(1500, 1500, 1800, 1);
  dormir(1);
  VERIFIER(api->sample(s, 0, 0.0, &e) == DS_OK && api->get_bench(s, &b) == DS_OK);
  VERIFIER(e.armed && b.asked[0] > 0.3f && b.asked[3] > 0.3f && e.position_m[2] < 0.1 && e.current_a < 1);
  voies(1500, 1500, 1000, 0);
  /* Cet ordinateur joint 5761 et rien d'autre ; le réseau local, rien. */
  VERIFIER(joignables(RESEAU_LOCAL) == 0 && joignables("127.0.0.1") == 1);
  dormir(0.5); /* un seul client à la fois */
  VERIFIER(configurator_repond() && !VU(DS_EVENT_NETWORK));
  dormir(0.5);
  int f = joindre(SOCK_STREAM, "127.0.0.1", 5761);
  VERIFIER(f >= 0);
  ordonner(f, 11, "ETABLI"); /* MSP_SET_NAME */
  VERIFIER(api->get_bench(s, &b) == DS_OK && b.app == DS_APP_CONNECTED);
  ordonner(f, 250, ""); /* MSP_EEPROM_WRITE */
  ordonner(f, 68, "");  /* MSP_REBOOT */
  for (double debut = maintenant(); !garde[DS_SAVED_KEPT]; dormir(0.02), evenements()) VERIFIER(maintenant() - debut < 5);
  close(f);
  dormir(0.5);
  au_sol();
  VERIFIER(garde[DS_SAVED_KEPT] == 1 && !garde[DS_SAVED_UNCHANGED] && !garde[DS_SAVED_RESTORED]);
  VERIFIER(api->get_bench(s, &b) == DS_OK && b.app == DS_APP_FREE);
  VERIFIER(api->destroy(s) == DS_OK && api->create(NULL, &s) == DS_OK);
  /* Sur la Lune, un vol part de 10 m ; à l'établi, le drone est posé. */
  VERIFIER(api->load_world(s, c, "lune") == DS_OK && api->set_bench(s, 1) == DS_OK);
  VERIFIER(api->set_input_source(s, 0, DS_INPUT_CALLER) == DS_OK);
  voies(1500, 1500, 1000, 0);
  VERIFIER(api->start(s, a[0], NULL, a[2], 1) == DS_OK);
  for (e.phase = 0; e.phase != DS_PHASE_FLYING; dormir(0.002)) VERIFIER(api->sample(s, 0, 0.0, &e) == DS_OK && !VU(DS_EVENT_FAILED));
  VERIFIER(e.position_m[2] < 0.3);
  VERIFIER(api->close_catalog(c) == DS_OK && api->destroy(s) == DS_OK);
  s = NULL;
}

/* Système qui refuse d'isoler un programme, comme Ubuntu 24.04 : le vol seul part et le joueur est averti deux fois ;
   contre un adversaire, ou si l'isolement est exigé, rien ne part. scripts/essai-c.sh impose ce refus. */
static void ports_ouverts(const char *base, char **a) {
  voler_ici(a);
  VERIFIER(reseau[DS_NETWORK_OPEN] == 2 && reseau[DS_NETWORK_NO_CONFIGURATOR] == 0);
  /* L'avertissement dit vrai, et l'essai « ports » sait donc voir un port ouvert. */
  VERIFIER(joignables(RESEAU_LOCAL) == 15);
  dormir(0.5);
  VERIFIER(configurator_repond());
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;

  preparer_duel(base, a, getenv("DRONE_PILOTE"));
  VERIFIER(api->start(s, a[0], NULL, a[2], 1) == DS_ERROR_NETWORK);
  VERIFIER(joignables("127.0.0.1") == 0 && api->destroy(s) == DS_OK);
  size_t n;
  char *toml = lire(fiche, &n);
  ouvrir(toml, n);
  free(toml);
  setenv("DRONE_RESEAU", "isole", 1);
  VERIFIER(api->start(s, a[0], a[1], a[2], 1) == DS_ERROR_NETWORK);
  VERIFIER(joignables("127.0.0.1") == 0 && api->destroy(s) == DS_OK);
  s = NULL;
}

/* Un fichier du joueur est remplacé d'un coup : un autre fichier prend son nom, sans rester à moitié écrit. */
static void enregistrer(void) {
  char dossier[] = "/tmp/reglages-XXXXXX", sous[64], f[80], part[96], erreur[256] = "x";
  VERIFIER(mkdtemp(dossier));
  snprintf(sous, sizeof sous, "%s/sous", dossier);
  snprintf(f, sizeof f, "%s/a.toml", sous);
  snprintf(part, sizeof part, "%s.part", f);
  VERIFIER(api->save_file(f, (const uint8_t *)"un", 2, erreur, sizeof erreur) == DS_OK && !erreur[0]);
  char ancien[80];
  snprintf(ancien, sizeof ancien, "%s/lien", sous);
  VERIFIER(link(f, ancien) == 0);
  VERIFIER(api->save_file(f, (const uint8_t *)"deux", 4, NULL, 0) == DS_OK);
  size_t n;
  char *neuf = lire(f, &n);
  VERIFIER(n == 4 && !memcmp(neuf, "deux", 4));
  free(neuf);
  neuf = lire(ancien, &n);
  VERIFIER(n == 2 && !memcmp(neuf, "un", 2) && access(part, F_OK) != 0);
  free(neuf);
  /* Un fichier n'est pas un dossier : refusé, et dit. */
  snprintf(part, sizeof part, "%s/b.toml", f);
  VERIFIER(api->save_file(part, NULL, 0, erreur, sizeof erreur) == DS_ERROR_FAILED && erreur[0]);
  VERIFIER(api->save_file(NULL, NULL, 0, NULL, 0) == DS_ERROR_ARGUMENT);
  unlink(f), unlink(ancien), rmdir(sous), rmdir(dossier);
}

/* Commandes des menus, sans supposer quel appareil est branché sur la machine. */
static void commandes(const char *toml, size_t n) {
  static DsControlsView vue;
  char dossier[] = "/tmp/commandes-XXXXXX", pourquoi[256] = "";
  DsControls *c = (DsControls *)1;
  VERIFIER(mkdtemp(dossier));
  VERIFIER(api->open_controls(dossier, NULL, NULL, NULL, 0) == DS_ERROR_ARGUMENT);
  VERIFIER(api->open_controls(NULL, NULL, &c, pourquoi, sizeof pourquoi) == DS_ERROR_ARGUMENT);
  VERIFIER(!c && pourquoi[0]);
  VERIFIER(api->controls_view(NULL, &vue) == DS_ERROR_ARGUMENT);
  VERIFIER(api->controls_choose(NULL, "x") == DS_ERROR_ARGUMENT);
  VERIFIER(api->controls_do(NULL, DS_CONTROL_START, 0) == DS_ERROR_ARGUMENT);
  VERIFIER(api->close_controls(NULL) == DS_OK);

  VERIFIER(api->open_controls(dossier, "0000:0000:absent", &c, NULL, 0) == DS_OK && c);
  VERIFIER(api->controls_view(c, NULL) == DS_ERROR_ARGUMENT);
  VERIFIER(api->controls_do(c, DS_CONTROL_MODE + 1, 0) == DS_ERROR_ARGUMENT);
  VERIFIER(api->controls_do(c, DS_CONTROL_INVERT, 4) == DS_ERROR_ARGUMENT);
  VERIFIER(api->controls_do(c, DS_CONTROL_START, 0) == DS_OK);
  dormir(0.3);
  VERIFIER(api->controls_view(c, &vue) == DS_OK && vue.device_count <= 8);
  /* L'appareil choisi est absent : aucun autre n'est pris, rien ne s'étalonne. */
  VERIFIER(vue.used == UINT32_MAX && !vue.wizard_active && !vue.has_sticks && !vue.saves);
  VERIFIER(!vue.device_count || vue.note == DS_NOTE_ABSENT);
  VERIFIER(api->controls_choose(c, NULL) == DS_OK);
  const double debut = maintenant();
  VERIFIER(api->close_controls(c) == DS_OK && maintenant() - debut < 1);
  VERIFIER(rmdir(dossier) == 0); /* rien d'écrit */

  ouvrir(toml, n);
  VERIFIER(api->choose_device(NULL, NULL) == DS_ERROR_ARGUMENT);
  VERIFIER(api->choose_device(s, "0000:0000:absent") == DS_OK);
  VERIFIER(api->set_input_source(s, 0, DS_INPUT_RADIO) == DS_OK);
  VERIFIER(api->choose_device(s, NULL) == DS_ERROR_STATE);
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
}

/* Réglages Betaflight : contrat, sans lancer Betaflight. */
static void reglages(const char *base) {
  DsCatalog *c;
  DsTuner *t = (DsTuner *)1;
  DsTuning bas, haut, r = {0};
  DsTunerView vue;
  char pourquoi[256] = "";
  VERIFIER(api->open_catalog(base, &c, NULL, 0) == DS_OK);
  VERIFIER(api->open_tuner(NULL, "5inch-6s", NULL, "x", "x", &t, NULL, 0) == DS_ERROR_ARGUMENT && !t);
  VERIFIER(api->open_tuner(c, "5inch-6s", NULL, "x", "", &t, pourquoi, sizeof pourquoi) == DS_ERROR_ARGUMENT && pourquoi[0]);
  VERIFIER(api->open_tuner(c, "absent", NULL, "x", "x", &t, NULL, 0) == DS_ERROR_FAILED && !t);
  VERIFIER(api->open_tuner(c, "5inch-6s", NULL, "x", "x", NULL, NULL, 0) == DS_ERROR_ARGUMENT);
  VERIFIER(api->open_tuner(c, "5inch-6s", "absent", "x", "x", &t, NULL, 0) == DS_ERROR_FAILED && !t);
  uint32_t etat = 9;
  VERIFIER(api->drone_prepared(NULL, "5inch-6s", NULL, "x", &etat) == DS_ERROR_ARGUMENT);
  VERIFIER(api->drone_prepared(c, "5inch-6s", NULL, "", &etat) == DS_ERROR_ARGUMENT);
  VERIFIER(api->drone_prepared(c, "5inch-6s", NULL, "x", NULL) == DS_ERROR_ARGUMENT);
  VERIFIER(api->drone_prepared(c, "absent", NULL, "x", &etat) == DS_ERROR_FAILED && etat == 9);
  VERIFIER(api->drone_prepared(c, "5inch-6s", NULL, "x", &etat) == DS_OK && etat == DS_PREPARED_NEVER);
  VERIFIER(api->open_tuner(c, "5inch-6s", "mars", "x", "x", &t, pourquoi, sizeof pourquoi) == DS_ERROR_FAILED && strstr(pourquoi, "mars-5kg"));
  VERIFIER(api->close_catalog(c) == DS_OK);
  VERIFIER(api->tuner_view(NULL, &vue) == DS_ERROR_ARGUMENT);
  VERIFIER(api->tuner_apply(NULL, &r) == DS_ERROR_ARGUMENT);
  VERIFIER(api->tuner_do(NULL, DS_TUNER_READ, 0) == DS_ERROR_ARGUMENT);
  VERIFIER(api->close_tuner(NULL) == DS_OK);

  VERIFIER(api->tuning_bounds(5, &bas, &haut) == DS_ERROR_ARGUMENT);
  VERIFIER(api->tuning_bounds(0, NULL, &haut) == DS_ERROR_ARGUMENT);
  VERIFIER(api->tuning_preset(0, 3, &r) == DS_ERROR_ARGUMENT);
  VERIFIER(api->tuning_preset(0, 0, NULL) == DS_ERROR_ARGUMENT);
  r.angle_limit = 45;
  for (uint32_t type = 0; type < 5; type++)
    for (uint32_t force = 0; force < 3; force++) {
      VERIFIER(api->tuning_bounds(type, &bas, &haut) == DS_OK);
      VERIFIER(api->tuning_preset(type, force, &r) == DS_OK && r.rates_type == type && r.angle_limit == 45);
      for (int i = 0; i < 12; i++) {
        const uint32_t v = r.axes[i / 4][i % 4];
        VERIFIER(v >= bas.axes[i / 4][i % 4] && v <= haut.axes[i / 4][i % 4]);
      }
    }
  /* « Actual » normal : 670 °/s demandés, sauf sur l'axe dont la limite est plus basse. */
  double pleine[3];
  VERIFIER(api->tuning_preset(3, 1, &r) == DS_OK);
  r.axes[2][3] = 500;
  VERIFIER(api->tuning_full_stick(&r, &pleine) == DS_OK);
  VERIFIER(pleine[0] > 669.9 && pleine[0] < 670.1 && pleine[1] == pleine[0] && pleine[2] == 500);
  r.rates_type = 5;
  VERIFIER(api->tuning_full_stick(&r, &pleine) == DS_ERROR_ARGUMENT);
  VERIFIER(api->tuning_full_stick(NULL, &pleine) == DS_ERROR_ARGUMENT);
}

static int reglages_ecoutes; /* ports ouverts pendant les demandes de réglages */
static DsTunerView attendre(DsTuner *t) {
  DsTunerView vue;
  const double debut = maintenant();
  do {
    dormir(0.02);
    reglages_ecoutes |= ports_ecoutes();
    VERIFIER(maintenant() - debut < 60 && api->tuner_view(t, &vue) == DS_OK);
  } while (vue.busy);
  return vue;
}

/* Système qui refuse d'isoler un programme : les réglages se lisent et l'écran sait que les ports s'ouvrent ;
   si l'isolement est exigé, Betaflight ne part pas. scripts/essai-c.sh impose ce refus. */
static void reglages_ouverts(const char *base, char **a) {
  DsCatalog *c;
  DsTuner *t;
  VERIFIER(api->open_catalog(base, &c, NULL, 0) == DS_OK);
  VERIFIER(api->open_tuner(c, "5inch-6s", NULL, a[0], a[2], &t, NULL, 0) == DS_OK);
  DsTunerView vue = attendre(t);
  /* L'essai « reglages_vrais » sait donc voir un port ouvert. */
  VERIFIER(vue.has_tuning && !vue.problem && vue.open_network == 1 && reglages_ecoutes == 15);
  VERIFIER(api->close_tuner(t) == DS_OK);
  reglages_ecoutes = 0;
  setenv("DRONE_RESEAU", "isole", 1);
  VERIFIER(api->open_tuner(c, "5inch-6s", NULL, a[0], a[2], &t, NULL, 0) == DS_OK);
  vue = attendre(t);
  VERIFIER(!vue.has_tuning && vue.problem == DS_TUNING_NETWORK && !vue.open_network && !reglages_ecoutes);
  VERIFIER(api->close_tuner(t) == DS_OK && api->close_catalog(c) == DS_OK);
}

static DsWorkshopView finir(DsWorkshop *w);
static DsWorkshopView demander(DsWorkshop *w, uint32_t action);
static void effacer_joueur(void);

/* Un montage gardé reçoit une fois les réglages que le pilote a faits sur le 5 pouces livré, à l'octet près. */
static void copie_reglee(const char *base, const char *dossier) {
  DsWorkshop *w;
  DsCatalog *c;
  char data[64], neuf[600], ordre[1400];
  uint32_t etat = 9;
  const uint32_t meme[3] = {DS_WORKSHOP_SAME, DS_WORKSHOP_SAME, DS_WORKSHOP_SAME};
  uint32_t autre[3] = {DS_WORKSHOP_SAME, DS_WORKSHOP_SAME, 0};
  snprintf(neuf, sizeof neuf, "%s-" COMPOSE, dossier);
  snprintf(ordre, sizeof ordre, "rm -rf '%s-local'", dossier);
  VERIFIER(system(ordre) == 0 && mkdtemp(joueur));
  snprintf(data, sizeof data, "%s/joueur", joueur);
  VERIFIER(api->open_workshop(data, "/absent", "/absent", dossier, &w, NULL, 0) == DS_OK);
  finir(w);
  VERIFIER(api->workshop_try(w, 0, &meme, NULL) == DS_OK && !finir(w).problem);
  /* Fermé aussitôt : la copie est faite quand même. */
  VERIFIER(api->workshop_do(w, DS_WORKSHOP_KEEP) == DS_OK && api->close_workshop(w) == DS_OK);
  snprintf(ordre, sizeof ordre, "cmp '%s/eeprom.bin' '%s/eeprom.bin'", dossier, neuf);
  VERIFIER(system(ordre) == 0);
  VERIFIER(api->open_player_library(base, NULL, data, &c, NULL, 0) == DS_OK);
  VERIFIER(api->drone_prepared(c, COMPOSE, NULL, neuf, &etat) == DS_OK && etat == DS_PREPARED_CHANGED);
  VERIFIER(api->close_catalog(c) == DS_OK);

  /* Une autre batterie : pas un octet des réglages ne change. */
  snprintf(ordre, sizeof ordre, "cp '%s/eeprom.bin' '%s/avant'", neuf, neuf);
  VERIFIER(system(ordre) == 0);
  VERIFIER(api->open_workshop(data, "/absent", "/absent", dossier, &w, NULL, 0) == DS_OK);
  VERIFIER(!finir(w).problem);
  DsWorkshopView v = {0};
  for (; autre[2] < 4; autre[2]++) {
    VERIFIER(api->workshop_try(w, 1, &autre, NULL) == DS_OK);
    v = finir(w);
    if (v.has_after && v.after.mass_kg != v.before.mass_kg) break;
  }
  VERIFIER(autre[2] < 4 && demander(w, DS_WORKSHOP_KEEP).kept && api->close_workshop(w) == DS_OK);
  snprintf(ordre, sizeof ordre, "cmp '%s/eeprom.bin' '%s/avant'", neuf, neuf);
  VERIFIER(system(ordre) == 0);
  effacer_joueur();
}

/* Le vrai Betaflight : un refus ne change rien, un réglage reste, l'origine revient. */
static void reglages_vrais(const char *base, char **a) {
  DsCatalog *c;
  DsTuner *t;
  char dossier[512];
  snprintf(dossier, sizeof dossier, "%s-reglages", a[2]);
  VERIFIER(api->open_catalog(base, &c, NULL, 0) == DS_OK);
  VERIFIER(api->open_tuner(c, "5inch-6s", NULL, a[0], dossier, &t, NULL, 0) == DS_OK);
  uint32_t etat = 9;
  VERIFIER(api->tuner_do(t, DS_TUNER_READ, 0) == DS_ERROR_STATE); /* une demande à la fois */
  DsTunerView vue = attendre(t);
  VERIFIER(vue.has_tuning && !vue.problem && !vue.done && !vue.open_network);
  /* Réglages vus : le drone est prêt. Un drone livré n'a jamais d'autres pièces. */
  VERIFIER(api->drone_prepared(c, "5inch-6s", NULL, dossier, &etat) == DS_OK && etat == DS_PREPARED_READY);
  VERIFIER(api->drone_prepared(c, "reference-5inch-6s", NULL, dossier, &etat) == DS_OK && etat == DS_PREPARED_READY);
  VERIFIER(api->drone_prepared(c, "5inch-6s", "titan", dossier, &etat) == DS_OK && etat == DS_PREPARED_NEVER);
  VERIFIER(api->close_catalog(c) == DS_OK);
  VERIFIER(api->tuner_apply(t, NULL) == DS_ERROR_ARGUMENT);
  VERIFIER(api->tuner_do(t, DS_TUNER_REPAIR + 1, 0) == DS_ERROR_ARGUMENT);
  const DsTuning origine = vue.tuning;
  DsTuning voulu = origine;
  voulu.angle_limit = 81;
  VERIFIER(api->tuner_apply(t, &voulu) == DS_OK);
  vue = attendre(t);
  VERIFIER(vue.problem == DS_TUNING_OUT_OF_RANGE && vue.value == 81 && vue.min == 10 && vue.max == 80);
  VERIFIER(!strcmp((const char *)vue.name, "angle_limit") && !vue.done);
  VERIFIER(!memcmp(&vue.tuning, &origine, sizeof origine));
  voulu.angle_limit = 40;
  VERIFIER(api->tuner_apply(t, &voulu) == DS_OK);
  vue = attendre(t);
  VERIFIER(!vue.problem && vue.done == 1 && vue.tuning.angle_limit == 40 && vue.versions[0].reason == 2);
  VERIFIER(api->tuner_do(t, DS_TUNER_RESET, 0) == DS_OK);
  vue = attendre(t);
  VERIFIER(!vue.problem && vue.done == 2 && !memcmp(&vue.tuning, &origine, sizeof origine));
  VERIFIER(vue.version_count >= 2 && vue.versions[0].reason == 5 && vue.versions[1].reason == 2);
  VERIFIER(api->tuner_do(t, DS_TUNER_RESTORE, vue.versions[1].number) == DS_OK);
  vue = attendre(t);
  VERIFIER(!vue.problem && vue.tuning.angle_limit == 40);
  VERIFIER(api->tuner_do(t, DS_TUNER_REPAIR, 0) == DS_OK);
  vue = attendre(t);
  VERIFIER(!vue.problem && vue.tuning.angle_limit == 40);
  copie_reglee(base, dossier);
  VERIFIER(api->tuner_do(t, DS_TUNER_RESTORE, 999999) == DS_OK);
  vue = attendre(t);
  VERIFIER(vue.problem == DS_TUNING_CHANGED && vue.tuning.angle_limit == 40);
  /* Fermé pendant une demande : rendu vite. */
  VERIFIER(api->tuner_do(t, DS_TUNER_RESET, 0) == DS_OK);
  dormir(0.3);
  const double debut = maintenant();
  VERIFIER(api->close_tuner(t) == DS_OK && maintenant() - debut < 3);

  char ordre[2048];
  /* Titan : son préréglage est lu, un réglage y reste, et rien de la Terre ne bouge. */
  snprintf(ordre, sizeof ordre, "rm -rf '%s-terre' && cp -r '%s' '%s-terre'", dossier, dossier, dossier);
  VERIFIER(system(ordre) == 0);
  VERIFIER(api->open_catalog(base, &c, NULL, 0) == DS_OK);
  VERIFIER(api->open_tuner(c, "5inch-6s", "titan", a[0], dossier, &t, NULL, 0) == DS_OK);
  vue = attendre(t);
  VERIFIER(vue.has_tuning && !vue.problem && vue.tuning.throttle_percent == 25 && origine.throttle_percent == 100);
  voulu = vue.tuning;
  voulu.angle_limit = 35;
  VERIFIER(api->tuner_apply(t, &voulu) == DS_OK);
  vue = attendre(t);
  VERIFIER(!vue.problem && vue.done == 1 && api->close_tuner(t) == DS_OK);
  VERIFIER(api->open_tuner(c, "5inch-6s", "titan", a[0], dossier, &t, NULL, 0) == DS_OK);
  vue = attendre(t);
  VERIFIER(vue.tuning.angle_limit == 35 && vue.tuning.throttle_percent == 25 && api->close_tuner(t) == DS_OK);
  printf("Ports ouverts pendant les réglages : %d\n", reglages_ecoutes);
  VERIFIER(!reglages_ecoutes);
  snprintf(ordre, sizeof ordre, "test -f '%s/titan/eeprom.bin' && diff -r -x titan '%s' '%s-terre'", dossier, dossier, dossier);
  VERIFIER(system(ordre) == 0);
  VERIFIER(api->close_catalog(c) == DS_OK);
}

static DsWorkshopView finir(DsWorkshop *w) {
  DsWorkshopView v;
  const double debut = maintenant();
  do {
    dormir(0.01);
    VERIFIER(maintenant() - debut < 250 && api->workshop_view(w, &v) == DS_OK);
  } while (v.busy);
  return v;
}

static DsWorkshopView demander(DsWorkshop *w, uint32_t action) {
  VERIFIER(api->workshop_do(w, action) == DS_OK);
  return finir(w);
}

static DsWorkshopView essayer(DsWorkshop *w, uint32_t drone, uint32_t genre, const char *piece) {
  uint32_t p[3] = {DS_WORKSHOP_SAME, DS_WORKSHOP_SAME, DS_WORKSHOP_SAME};
  DsWorkshopPart x;
  for (p[genre] = 0; api->workshop_part(w, genre, p[genre], &x) == DS_OK; p[genre]++)
    if (!strcmp((char *)x.id, piece)) break;
  VERIFIER(!strcmp((char *)x.id, piece) && api->workshop_try(w, drone, &p, NULL) == DS_OK);
  return finir(w);
}

/* Empreinte de tout ce qui n'appartient pas à l'atelier. */
static void empreinte(char out[65]) {
  char ordre[512];
  snprintf(ordre, sizeof ordre, "cd '%s' && find . -path ./joueur/drones -prune -o -path ./joueur/built -prune -o "
           "! -name built.lock -type f -print0 | sort -z | xargs -0 sha256sum | sha256sum", joueur);
  FILE *f = popen(ordre, "r");
  VERIFIER(f && fscanf(f, "%64s", out) == 1 && pclose(f) == 0);
}

static double masse(const DsCatalog *c, const char *id) {
  DsVehicle v;
  VERIFIER(api->create(NULL, &s) == DS_OK && api->choose_vehicle(s, 0, c, id) == DS_OK);
  VERIFIER(api->get_vehicle(s, 0, &v) == DS_OK && v.cells == 6 && api->destroy(s) == DS_OK);
  s = NULL;
  return v.mass_kg;
}

/* Composer un drone comme l'écran, puis le choisir comme les autres. */
static void atelier(const char *base) {
  char data[64], ordre[512], avant[65], apres[65], m[256] = "";
  DsWorkshop *w = (DsWorkshop *)1;
  DsWorkshopView v;
  DsWorkshopDrone d;
  DsWorkshopPart x;
  DsCatalog *c;
  DsCatalogView liste;
  VERIFIER(mkdtemp(joueur));
  snprintf(data, sizeof data, "%s/joueur", joueur);
  /* Réglages Betaflight, profil, et un voisin du dossier : rien de cela n'est à l'atelier. */
  snprintf(ordre, sizeof ordre, "cd '%s' && mkdir -p joueur/sitl joueur/profiles/essai && "
           "for f in voisin joueur/sitl/eeprom.bin joueur/profiles/essai/controls.toml; do echo \"$f\" >\"$f\"; done", joueur);
  VERIFIER(system(ordre) == 0);
  empreinte(avant);

  VERIFIER(api->open_workshop(NULL, "x", "x", "x", &w, m, sizeof m) == DS_ERROR_ARGUMENT && !w && m[0]);
  VERIFIER(api->open_workshop("", "x", "x", "x", &w, NULL, 0) == DS_ERROR_ARGUMENT);
  VERIFIER(api->open_workshop(data, "x", "x", "x", NULL, NULL, 0) == DS_ERROR_ARGUMENT);
  VERIFIER(api->workshop_view(NULL, &v) == DS_ERROR_ARGUMENT && api->workshop_do(NULL, DS_WORKSHOP_KEEP) == DS_ERROR_ARGUMENT);
  VERIFIER(api->close_workshop(NULL) == DS_OK);

  VERIFIER(api->open_workshop(data, "/absent", "/absent", "/absent", &w, m, sizeof m) == DS_OK && !m[0]);
  VERIFIER(api->workshop_view(w, &v) == DS_OK && (v.busy || v.done == 1));
  v = finir(w);
  VERIFIER(!v.problem && v.done == 1 && v.drone_count == 1 && v.has_before && !v.kept && !v.finding_count);
  VERIFIER(v.part_counts[DS_WORKSHOP_PROP] == 3 && v.part_counts[DS_WORKSHOP_MOTOR] == 3 && v.part_counts[DS_WORKSHOP_BATTERY] == 4);
  VERIFIER(api->workshop_drone(w, 0, &d) == DS_OK && d.model && !d.id[0] && !d.ready);
  VERIFIER(api->workshop_part(w, DS_WORKSHOP_BATTERY, v.parts[DS_WORKSHOP_BATTERY], &x) == DS_OK && !x.local);
  VERIFIER(!strcmp((char *)x.id, "battery/generic") && x.values[0] == 6 && proche(x.values[1], 1.3));
  VERIFIER(api->workshop_drone(w, 1, &d) == DS_ERROR_ARGUMENT && api->workshop_part(w, 3, 0, &x) == DS_ERROR_ARGUMENT);
  const uint32_t faux[3] = {0, 3, 0};
  VERIFIER(api->workshop_try(w, 0, &faux, NULL) == DS_ERROR_ARGUMENT && api->workshop_try(w, 0, NULL, NULL) == DS_ERROR_ARGUMENT);
  VERIFIER(api->workshop_do(w, DS_WORKSHOP_STOP + 1) == DS_ERROR_ARGUMENT && api->workshop_do(w, DS_WORKSHOP_STOP) == DS_OK);

  /* Forme : bras plus courts, dessinés, puis oubliés. */
  const uint32_t rien[3] = {DS_WORKSHOP_SAME, DS_WORKSHOP_SAME, DS_WORKSHOP_SAME};
  DsWorkshopShape f = v.shape;
  DsWorkshopModel dessin, garde;
  VERIFIER(f.layout == DS_LAYOUT_X && proche(f.front_m, 0.1103));
  f.front_m = v.shape_low.front_m / 2;
  VERIFIER(api->workshop_try(w, 0, &rien, &f) == DS_ERROR_ARGUMENT);
  f.front_m = 0.100;
  VERIFIER(api->workshop_try(w, 0, &rien, &f) == DS_OK);
  v = finir(w);
  VERIFIER(!v.problem && proche(v.shape.front_m, 0.100) && v.after.agility[0] > 0);
  VERIFIER(api->workshop_model(w, 0, &dessin) == DS_OK && api->workshop_model(w, 1, &garde) == DS_OK);
  VERIFIER(dessin.count > 15 && garde.count == dessin.count && dessin.pieces[0].mesh.name && dessin.cg_m[2] > 0);
  VERIFIER(api->workshop_model(w, 0, NULL) == DS_ERROR_ARGUMENT);

  v = essayer(w, 0, DS_WORKSHOP_BATTERY, "battery/generic-2200");
  VERIFIER(v.after.mass_kg > v.before.mass_kg + 0.1 && v.after.endurance_s[0][0] > v.before.endurance_s[0][0]);
  VERIFIER(v.after.source == DS_SOURCE_SUPPOSED && v.after.hover[0] > 0 && v.after.hover[0] < v.after.hover[1]);
  v = demander(w, DS_WORKSHOP_KEEP);
  VERIFIER(!v.problem && v.kept && v.drone == 1 && v.drone_count == 2);
  VERIFIER(api->workshop_drone(w, 1, &d) == DS_OK && !strcmp((char *)d.id, COMPOSE) && d.ready);
  VERIFIER(demander(w, DS_WORKSHOP_VALIDATE).problem == DS_WORKSHOP_NO_PROGRAM);

  /* Dans la liste, après ce qui est livré, et choisi comme un drone livré, qui ne change pas. */
  VERIFIER(api->open_library(base, NULL, &c, m, sizeof m) == DS_OK && api->catalog_view(c, &liste) == DS_OK);
  const uint32_t livres = liste.count;
  VERIFIER(api->close_catalog(c) == DS_OK);
  VERIFIER(api->open_player_library(base, NULL, data, &c, m, sizeof m) == DS_OK && api->catalog_view(c, &liste) == DS_OK);
  const DsContent *k = &liste.contents[livres];
  VERIFIER(liste.count == livres + 1 && !strcmp(k->id, COMPOSE) && !strcmp(k->kind, "drone") && !strcmp(k->title_fr, "5 pouces générique 2"));
  VERIFIER(k->state == DS_CONTENT_AVAILABLE && !k->calibrated && !k->community && k->check == DS_CHECK_NEVER);
  const double livre = masse(c, "5inch-6s");
  VERIFIER(proche(masse(c, COMPOSE), v.after.mass_kg) && !proche(livre, v.after.mass_kg));
  /* Une autre pièce : le même catalogue donne la nouvelle masse. */
  v = essayer(w, 1, DS_WORKSHOP_BATTERY, "battery/generic-1100");
  VERIFIER(!proche(masse(c, COMPOSE), v.after.mass_kg)); /* rien n'est écrit avant de garder */
  v = demander(w, DS_WORKSHOP_KEEP);
  VERIFIER(!v.problem && v.drone == 1 && v.drone_count == 2 && proche(masse(c, COMPOSE), v.after.mass_kg));
  VERIFIER(api->close_catalog(c) == DS_OK && api->close_workshop(w) == DS_OK);
  empreinte(apres);
  VERIFIER(!strcmp(avant, apres));

  /* Un drone au nom d'un drone livré, avec les fichiers d'un autre : refusé, sans rien cacher. */
  snprintf(ordre, sizeof ordre, "cd '%s' && for d in drones built; do cp -r $d/generic-5in-2 $d/5inch-6s; done", data);
  VERIFIER(system(ordre) == 0);
  VERIFIER(api->open_player_library(base, NULL, data, &c, m, sizeof m) == DS_OK && api->catalog_view(c, &liste) == DS_OK);
  VERIFIER(liste.count == livres + 2 && !strcmp(liste.contents[livres].id, "local/5inch-6s") && liste.contents[livres].state == DS_CONTENT_REFUSED);
  VERIFIER(proche(masse(c, "5inch-6s"), livre));
  VERIFIER(api->create(NULL, &s) == DS_OK && api->choose_vehicle(s, 0, c, "5inch-6s") == DS_OK);
  refuse_drone(c, "local/5inch-6s", "abîmés");
  refuse_drone(c, "local/absent", "absente");
  /* Fiche changée après sa fabrication : jamais l'ancien montage en vol. */
  snprintf(ordre, sizeof ordre, "cd '%s/drones/generic-5in-2/rev' && cp 000001.json 000003.json", data);
  VERIFIER(system(ordre) == 0);
  refuse_drone(c, COMPOSE, "garder de nouveau");
  VERIFIER(api->close_catalog(c) == DS_OK);
  snprintf(ordre, sizeof ordre, "cd '%s' && rm -r drones/5inch-6s built/5inch-6s drones/generic-5in-2/rev/000003.json", data);
  VERIFIER(system(ordre) == 0);

  /* Sans dossier du joueur : aucun drone composé, et rien n'est créé. */
  VERIFIER(api->open_player_library(base, NULL, "/tmp/essai-atelier-absent", &c, m, sizeof m) == DS_OK && api->catalog_view(c, &liste) == DS_OK);
  VERIFIER(liste.count == livres && access("/tmp/essai-atelier-absent", F_OK));
  refuse_drone(c, COMPOSE, "absent de l'atelier");
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
  VERIFIER(api->close_catalog(c) == DS_OK);
}

static void effacer_joueur(void) {
  char ordre[64];
  snprintf(ordre, sizeof ordre, "rm -r '%s'", joueur);
  VERIFIER(system(ordre) == 0);
}

/* Composer, le vrai vol automatique si DRONE_HEADLESS est donné, puis le drone composé dans une session. */
static void atelier_vole(const char *base, char **a) {
  char data[64];
  DsWorkshop *w;
  DsWorkshopView v;
  DsWorkshopDrone d;
  DsCatalog *c;
  DsSeatState e;
  atelier(base);
  snprintf(data, sizeof data, "%s/joueur", joueur);
  const char *headless = getenv("DRONE_HEADLESS");
  VERIFIER(api->open_workshop(data, headless ? headless : "/absent", a[0], "/absent", &w, NULL, 0) == DS_OK);
  finir(w);
  const uint32_t meme[3] = {DS_WORKSHOP_SAME, DS_WORKSHOP_SAME, DS_WORKSHOP_SAME};
  VERIFIER(api->workshop_try(w, 1, &meme, NULL) == DS_OK && finir(w).kept);
  if (headless) {
    const double debut = maintenant();
    v = demander(w, DS_WORKSHOP_VALIDATE);
    printf("Drone composé : code %u, %.0f s\n", v.problem, maintenant() - debut);
    VERIFIER(!v.problem && api->workshop_drone(w, 1, &d) == DS_OK && d.check == DS_CHECK_FLOWN);
  }
  VERIFIER(api->close_workshop(w) == DS_OK);
  VERIFIER(api->open_player_library(base, NULL, data, &c, NULL, 0) == DS_OK && api->create(NULL, &s) == DS_OK);
  VERIFIER(api->choose_vehicle(s, 0, c, COMPOSE) == DS_OK && api->close_catalog(c) == DS_OK);
  charger(PARCOURS);
  VERIFIER(api->set_input_source(s, 0, DS_INPUT_CALLER) == DS_OK);
  voies(1500, 1500, 1000, 0);
  VERIFIER(api->start(s, a[0], NULL, a[2], 1) == DS_OK);
  const double depart = maintenant();
  do {
    dormir(0.02), evenements();
    VERIFIER(api->sample(s, 0, 0.0, &e) == DS_OK && maintenant() - depart < 25 && !VU(DS_EVENT_FAILED));
  } while (e.phase != DS_PHASE_FLYING || !e.has_report || e.arming_blocks);
  VERIFIER(api->destroy(s) == DS_OK);
  s = NULL;
  effacer_joueur();
}

/* Vols avec le vrai Betaflight. scripts/essai-c.sh demande cette liste et les lance ensemble, un programme chacun. */
static const struct {
  const char *nom;
  void (*voler)(const char *base, char **a);
  const char *base; /* variable qui donne le catalogue */
} SCENES[] = {
    {"reglages_vrais", reglages_vrais, "DRONE_BASE"},
    {"reglages_ouverts", reglages_ouverts, "DRONE_BASE"},
    {"atelier_vole", atelier_vole, "DRONE_BASE"},
    {"vol", vol, "DRONE_BASE"},
    {"mondes_voles", mondes_voles, "DRONE_BASE"},
    {"vent_en_vol", vent_en_vol, "DRONE_BASE"},
    {"profil_rouvert", profil_rouvert, "DRONE_BASE_COURTE"},
    {"sortir", sortir, "DRONE_BASE_COURTE"},
    {"lecon_volee", lecon_volee, "DRONE_BASE"},
    {"course", course, "DRONE_BASE"},
    {"duel_sans_adversaire", duel_sans_adversaire, "DRONE_BASE"},
    {"duel_quitte", duel_quitte, "DRONE_BASE"},
    {"duel_pose", duel_pose, "DRONE_BASE"},
    {"duel", duel, "DRONE_BASE"},
    {"cycles", cycles, "DRONE_BASE"},
    {"etabli", etabli, "DRONE_BASE"},
    {"ports", ports, "DRONE_BASE"},
    {"ports_ouverts", ports_ouverts, "DRONE_BASE"},
};
#define NOMBRE_SCENES (sizeof SCENES / sizeof *SCENES)

/* « scenes » : leurs noms. Sinon bibliothèque et deux fiches : tout sauf les vols ; puis Betaflight, ses
   réglages, un dossier et un nom : ce vol seul. */
int main(int argc, char **argv) {
  if (getenv("RECITER")) return reciter();
  if (argc == 2 && !strcmp(argv[1], "scenes")) {
    for (size_t k = 0; k < NOMBRE_SCENES; k++) puts(SCENES[k].nom);
    return 0;
  }
  if (argc != 4 && argc != 8) return 2;
  void *lib = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
  if (!lib) return fprintf(stderr, "%s\n", dlerror()), 1;
  const DsApi *(*get)(uint32_t);
  *(void **)&get = dlsym(lib, "ds_get_api");
  VERIFIER(get && !get(DS_API_VERSION + 1) && !get(DS_API_VERSION - 1) && !get(0));
  api = get(DS_API_VERSION);
  VERIFIER(api && api->version == DS_API_VERSION && api->size == sizeof *api);
  char raisons[128];
  VERIFIER(api->arming_reasons(0, raisons, sizeof raisons) == 0 && !raisons[0]);
  api->arming_reasons(1u << 7 | 1u << 8, raisons, sizeof raisons);
  VERIFIER(!strcmp(raisons, "gaz non bas, drone trop incliné"));
  if (argc == 8) {
    fiche = argv[2];
    for (size_t k = 0; k < NOMBRE_SCENES; k++)
      if (!strcmp(argv[7], SCENES[k].nom)) return SCENES[k].voler(getenv(SCENES[k].base), argv + 4), puts("OK"), 0;
    return fprintf(stderr, "scène inconnue : %s\n", argv[7]), 2;
  }
  size_t n;
  char *toml = lire(argv[2], &n);
  size_t m;
  char *petit = lire(argv[3], &m);
  contrat(toml, n);
  enregistrer();
  commandes(toml, n);
  drones(toml, n, petit, m);
  free(petit);
  carte(toml, n);
  paquet(toml, n, getenv("DRONE_PAQUET"));
  catalogue(toml, n, getenv("DRONE_BASE"));
  catalogue_abime(getenv("DRONE_BASE"));
  extensions(getenv("DRONE_BASE"), getenv("DRONE_ARCHIVES"));
  reglages(getenv("DRONE_BASE"));
  atelier(getenv("DRONE_BASE"));
  meteo(getenv("DRONE_BASE"));
  modes(getenv("DRONE_BASE"));
  mondes(getenv("DRONE_BASE"));
  lecons(getenv("DRONE_BASE"));
  adversaires(getenv("DRONE_BASE"));
  duel_choisi(getenv("DRONE_BASE"));
  records_absents(getenv("DRONE_BASE"));
  free(toml);
  effacer_joueur();
  puts("OK");
  return 0;
}
