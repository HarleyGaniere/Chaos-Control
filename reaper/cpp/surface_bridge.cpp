// Bridge between REAPER's C++ control surface interface and Chaos Control's Rust code.
//
// REAPER creates surfaces through a factory and later deletes them with `delete` (for example
// every time Preferences are applied). The destructor below tells Rust, so the Rust side can
// blank the X-Touch and close its MIDI ports.

#include <stddef.h>

class MediaTrack;

// The interface below is copied unchanged from REAPER's SDK header (reaper_plugin.h), so the
// object layout matches what REAPER expects.
class IReaperControlSurface
{
  public:
    IReaperControlSurface() { }
    virtual ~IReaperControlSurface() { }

    virtual const char *GetTypeString()=0; // simple unique string with only A-Z, 0-9, no spaces or other chars
    virtual const char *GetDescString()=0; // human readable description (can include instance specific info)
    virtual const char *GetConfigString()=0; // string of configuration data

    virtual void CloseNoReset() { } // close without sending "reset" messages, prevent "reset" being sent on destructor


    virtual void Run() { } // called 30x/sec or so.


    // these will be called by the host when states change etc
    virtual void SetTrackListChange() { }
    virtual void SetSurfaceVolume(MediaTrack *trackid, double volume) { }
    virtual void SetSurfacePan(MediaTrack *trackid, double pan) { }
    virtual void SetSurfaceMute(MediaTrack *trackid, bool mute) { }
    virtual void SetSurfaceSelected(MediaTrack *trackid, bool selected) { }
    virtual void SetSurfaceSolo(MediaTrack *trackid, bool solo) { } // trackid==master means "any solo"
    virtual void SetSurfaceRecArm(MediaTrack *trackid, bool recarm) { }
    virtual void SetPlayState(bool play, bool pause, bool rec) { }
    virtual void SetRepeatState(bool rep) { }
    virtual void SetTrackTitle(MediaTrack *trackid, const char *title) { }
    virtual bool GetTouchState(MediaTrack *trackid, int isPan) { return false; }
    virtual void SetAutoMode(int mode) { } // automation mode for current track

    virtual void ResetCachedVolPanStates() { } // good to flush your control states here

    virtual void OnTrackSelection(MediaTrack *trackid) { } // track was selected

    virtual bool IsKeyDown(int key) { return false; } // VK_CONTROL, VK_MENU, VK_SHIFT, etc, whatever makes sense for your surface

    virtual int Extended(int call, void *parm1, void *parm2, void *parm3) { return 0; } // return 0 if unsupported
};

extern "C" {
// Implemented in Rust (reaper/src/surface_bridge.rs). `t` is the Rust instance.
const char* chaos_cs_type_string(void* t);
const char* chaos_cs_desc_string(void* t);
const char* chaos_cs_config_string(void* t);
void chaos_cs_close_no_reset(void* t);
void chaos_cs_run(void* t);
void chaos_cs_set_surface_volume(void* t, MediaTrack* track, double volume);
void chaos_cs_set_surface_pan(void* t, MediaTrack* track, double pan);
bool chaos_cs_get_touch_state(void* t, MediaTrack* track, int is_pan);
int chaos_cs_extended(void* t, int call, void* parm1, void* parm2, void* parm3);
void chaos_cs_drop(void* t);
}

namespace {
class ChaosSurface : public IReaperControlSurface {
  void* t_;

public:
  explicit ChaosSurface(void* t) : t_(t) {}
  virtual ~ChaosSurface() { chaos_cs_drop(t_); }

  virtual const char* GetTypeString() { return chaos_cs_type_string(t_); }
  virtual const char* GetDescString() { return chaos_cs_desc_string(t_); }
  virtual const char* GetConfigString() { return chaos_cs_config_string(t_); }
  virtual void CloseNoReset() { chaos_cs_close_no_reset(t_); }
  virtual void Run() { chaos_cs_run(t_); }
  virtual void SetSurfaceVolume(MediaTrack* track, double volume) { chaos_cs_set_surface_volume(t_, track, volume); }
  virtual void SetSurfacePan(MediaTrack* track, double pan) { chaos_cs_set_surface_pan(t_, track, pan); }
  virtual bool GetTouchState(MediaTrack* track, int is_pan) { return chaos_cs_get_touch_state(t_, track, is_pan); }
  virtual int Extended(int call, void* parm1, void* parm2, void* parm3) {
    return chaos_cs_extended(t_, call, parm1, parm2, parm3);
  }
};
}  // namespace

extern "C" IReaperControlSurface* chaos_cs_create(void* t) { return new ChaosSurface(t); }
